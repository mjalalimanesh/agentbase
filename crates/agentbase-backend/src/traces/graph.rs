//! Resolve only exact, in-scope endpoint references. Timeline order, labels and
//! apparent overlap are never evidence of agent delegation.
use super::{Basis, Finding, Link, LinkKind, Role, Span, Trace};
use crate::model::ResourceId;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    Recorded,
    Inferred,
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    MissingSource,
    MissingTarget,
    MissingCarrier,
    InconsistentCarrier,
    AmbiguousHandoff,
    UnobservedHandoff,
    UnobservedMessage,
    InvalidRetry,
    Cycle,
    TimingMismatch,
    MissingFindingSpan,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    pub link: Link,
    pub state: LinkState,
    pub reason: Option<Reason>,
    pub timing_mismatch: bool,
}

impl Relationship {
    pub fn carries_work(&self) -> bool {
        self.state == LinkState::Recorded
            && !matches!(self.link.kind, LinkKind::Reference | LinkKind::Message)
    }

    fn unresolved(&mut self, reason: Reason) {
        self.state = LinkState::Unresolved;
        self.reason = Some(reason);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gap {
    pub span: ResourceId,
    pub reason: Reason,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Graph {
    pub version: u8,
    pub observed_through_ms: Option<u64>,
    pub id: ResourceId,
    pub spans: Vec<Span>,
    pub relationships: Vec<Relationship>,
    /// The same edge IDs used by incident analysis, for client path navigation.
    pub work_links: BTreeSet<ResourceId>,
    pub findings: Vec<Finding>,
    pub gaps: Vec<Gap>,
}

fn resolve(trace: &Trace, link: Link) -> Relationship {
    let mut rel = Relationship {
        state: if link.basis == Basis::Proposed {
            LinkState::Inferred
        } else {
            LinkState::Recorded
        },
        link,
        reason: None,
        timing_mismatch: false,
    };
    let Some(from) = trace.spans.get(&rel.link.from) else {
        rel.unresolved(Reason::MissingSource);
        return rel;
    };
    let Some(to) = rel.link.to.as_ref().and_then(|id| trace.spans.get(id)) else {
        rel.unresolved(Reason::MissingTarget);
        return rel;
    };
    if let Some(via) = rel.link.via.as_ref() {
        let Some(carrier) = trace.spans.get(via) else {
            rel.unresolved(Reason::MissingCarrier);
            return rel;
        };
        if !matches!(
            (carrier.role, rel.link.kind),
            (Role::Handoff, LinkKind::Handoff) | (Role::Message, LinkKind::Message)
        ) || carrier.parent.as_ref().is_some_and(|id| id != &from.id)
            || via == &from.id
            || via == &to.id
        {
            rel.unresolved(Reason::InconsistentCarrier);
            return rel;
        }
    }
    if rel.link.kind == LinkKind::Retry
        && (from.task.is_none()
            || from.task != to.task
            || from.attempt.zip(to.attempt).is_none_or(|(a, b)| a >= b))
    {
        rel.unresolved(Reason::InvalidRetry);
        return rel;
    }
    if from.id == to.id {
        rel.unresolved(Reason::Cycle);
        return rel;
    }
    // Skew or asynchronous delivery may affect timestamps. Preserve explicit
    // structural references even when the timing cannot support a duration.
    if rel.carries_work() {
        rel.timing_mismatch = from.start_ms.zip(to.start_ms).is_some_and(|(a, b)| a > b)
            || (rel.link.kind == LinkKind::Parent
                && from.end_ms.zip(to.end_ms).is_some_and(|(a, b)| a < b))
            || (matches!(rel.link.kind, LinkKind::Retry | LinkKind::Dependency)
                && from.end_ms.zip(to.start_ms).is_some_and(|(a, b)| a > b));
    }
    rel
}

type Paths<'a> = BTreeMap<&'a ResourceId, BTreeSet<&'a ResourceId>>;

fn reaches(paths: &Paths<'_>, start: &ResourceId, target: &ResourceId) -> bool {
    let mut visited = BTreeSet::new();
    let mut pending = vec![start];
    while let Some(current) = pending.pop() {
        if current == target {
            return true;
        }
        if visited.insert(current)
            && let Some(next) = paths.get(current)
        {
            pending.extend(next.iter().copied());
        }
    }
    false
}

fn reject_cycles(edges: &mut [Relationship]) {
    let mut paths = Paths::new();
    for edge in edges.iter().filter(|e| e.carries_work()) {
        if let Some(target) = &edge.link.to {
            paths.entry(&edge.link.from).or_default().insert(target);
        }
    }
    let cycles: Vec<_> = edges
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.carries_work()
                && e.link
                    .to
                    .as_ref()
                    .is_some_and(|to| reaches(&paths, to, &e.link.from))
        })
        .map(|(i, _)| i)
        .collect();
    for index in cycles {
        edges[index].unresolved(Reason::Cycle);
    }
}

// Instrumentation can name a handoff in "via" or start a link at the
// handoff span itself. Ordinary senders may make multiple distinct transfers.
fn carrier<'a>(trace: &Trace, link: &'a Link) -> Option<&'a ResourceId> {
    if link.kind != LinkKind::Handoff || link.basis == Basis::Proposed {
        return None;
    }
    link.via
        .as_ref()
        .or_else(|| (trace.spans.get(&link.from)?.role == Role::Handoff).then_some(&link.from))
}

fn check_handoffs(trace: &Trace, edges: &mut [Relationship]) {
    #[derive(Default)]
    struct Claims<'a> {
        senders: BTreeSet<&'a ResourceId>,
        recipients: BTreeSet<&'a ResourceId>,
        expectations: BTreeSet<&'a BTreeSet<super::Capability>>,
    }
    // Inspect claims before narrowing to resolved edges. An explicit recipient
    // whose span has not arrived yet can still contradict another delivery.
    let mut claims = BTreeMap::<_, Claims>::new();
    for link in trace.links.values() {
        let Some(id) = carrier(trace, link) else {
            continue;
        };
        let entry = claims.entry(id).or_default();
        if link.via.is_some() {
            entry.senders.insert(&link.from);
        }
        entry.recipients.extend(link.to.as_ref());
        entry.expectations.extend(link.expected_grants.as_ref());
    }
    for edge in edges.iter_mut().filter(|e| e.carries_work()) {
        if let Some(c) = carrier(trace, &edge.link).and_then(|id| claims.get(id))
            && (c.senders.len() > 1 || c.recipients.len() > 1 || c.expectations.len() > 1)
        {
            edge.unresolved(Reason::AmbiguousHandoff);
        }
    }
}

pub fn assemble(trace: &Trace) -> Graph {
    let mut spans: Vec<_> = trace.spans.values().cloned().collect();
    spans.sort_by_key(|s| (s.start_ms.unwrap_or(u64::MAX), s.id.clone()));
    let mut relationships: Vec<_> = trace
        .links
        .values()
        .cloned()
        .map(|link| resolve(trace, link))
        .collect();
    for span in &spans {
        if let Some(parent) = &span.parent {
            relationships.push(resolve(
                trace,
                Link {
                    id: ResourceId::derive(&[
                        b"parent/v1",
                        span.id.as_str().as_bytes(),
                        parent.as_str().as_bytes(),
                    ]),
                    kind: LinkKind::Parent,
                    basis: Basis::Native,
                    from: parent.clone(),
                    to: Some(span.id.clone()),
                    via: None,
                    expected_grants: None,
                    planned: false,
                    wait_ms: None,
                },
            ));
        }
    }
    check_handoffs(trace, &mut relationships);
    reject_cycles(&mut relationships);
    let mut gaps = vec![];
    for s in &spans {
        let mut missing = |reason| {
            gaps.push(Gap {
                span: s.id.clone(),
                reason,
            })
        };
        if s.start_ms.zip(s.end_ms).is_some_and(|(a, b)| a > b)
            || s.last_progress_ms.is_some_and(|p| {
                s.start_ms.is_some_and(|a| p < a) || s.end_ms.is_some_and(|b| p > b)
            })
        {
            missing(Reason::TimingMismatch);
        }
        let (kind, reason) = match s.role {
            Role::Handoff => (LinkKind::Handoff, Reason::UnobservedHandoff),
            Role::Message => (LinkKind::Message, Reason::UnobservedMessage),
            _ => continue,
        };
        if !relationships.iter().any(|r| {
            r.state == LinkState::Recorded
                && r.link.kind == kind
                && (r.link.from == s.id || r.link.via.as_ref() == Some(&s.id))
        }) {
            missing(reason);
        }
    }
    for finding in trace.findings.values() {
        if !trace.spans.contains_key(&finding.span) {
            gaps.push(Gap {
                span: finding.span.clone(),
                reason: Reason::MissingFindingSpan,
            });
        }
    }
    Graph {
        version: 1,
        observed_through_ms: trace.observed_through_ms,
        id: trace.id.clone(),
        spans,
        work_links: relationships
            .iter()
            .filter(|r| r.carries_work())
            .map(|r| r.link.id.clone())
            .collect(),
        relationships,
        findings: trace.findings.values().cloned().collect(),
        gaps,
    }
}
