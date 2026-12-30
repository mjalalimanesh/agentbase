//! Candidates for diagnosis, never judgments on task intent or tool necessity.
use super::{Graph, LinkKind, ResourceId, Role, Serialize};
use crate::traces::{Outcome, Span};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PatternKind {
    PossibleStall,
    RepeatedFailure,
    RepeatedTool,
    DependencyWait,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pattern {
    pub kind: PatternKind,
    pub spans: Vec<ResourceId>,
    pub link: Option<ResourceId>,
    pub duration_ms: Option<u64>,
}

fn stall(span: &Span, watermark: Option<u64>) -> Option<Pattern> {
    if span.outcome != Outcome::Open || span.end_ms.is_some() {
        return None;
    }
    let last = span.last_progress_ms?;
    if last < span.start_ms? {
        return None;
    }
    let silence = watermark?.checked_sub(last)?;
    (silence > span.budget_ms?).then(|| Pattern {
        kind: PatternKind::PossibleStall,
        spans: vec![span.id.clone()],
        link: None,
        duration_ms: Some(silence),
    })
}

pub(super) fn detect(g: &Graph, elapsed: Option<u64>) -> Vec<Pattern> {
    let mut output = vec![];
    let mut expected = BTreeSet::new();
    for e in g.relationships.iter().filter(|e| e.carries_work()) {
        let Some(to) = e.link.to.as_ref() else {
            continue;
        };
        if e.link.planned && e.link.kind == LinkKind::Retry {
            expected.insert(to);
        }
        if let Some(wait) = e.link.wait_ms
            && !e.timing_mismatch
            && matches!(
                e.link.kind,
                LinkKind::Dependency | LinkKind::Delegation | LinkKind::Handoff
            )
            && wait >= 1000
            && elapsed.is_some_and(|t| wait <= t && wait * 10 >= t)
        {
            output.push(Pattern {
                kind: PatternKind::DependencyWait,
                spans: vec![e.link.from.clone(), to.clone()],
                link: Some(e.link.id.clone()),
                duration_ms: Some(wait),
            });
        }
    }
    let mut failures = BTreeMap::<_, BTreeMap<_, _>>::new();
    let mut calls = BTreeMap::<_, BTreeMap<_, _>>::new();
    for span in &g.spans {
        if let Some(candidate) = stall(span, g.observed_through_ms) {
            output.push(candidate);
        }
        if expected.contains(&span.id) {
            continue;
        }
        if let (Some(task), Some(attempt)) = (&span.task, span.attempt)
            && span.outcome == Outcome::Failed
        {
            failures
                .entry(task)
                .or_default()
                .entry(attempt)
                .or_insert(span.id.clone());
        }
        if let (Some(attempt), Some(operation), Some(call), Some(tool)) =
            (&span.attempt_id, &span.operation, &span.call, span.tool)
            && span.role == Role::Tool
            && span.outcome == Outcome::Succeeded
        {
            calls
                .entry((attempt, operation, tool))
                .or_default()
                .entry(call)
                .or_insert(span.id.clone());
        }
    }
    for attempts in failures.values().filter(|a| a.len() >= 2) {
        output.push(Pattern {
            kind: PatternKind::RepeatedFailure,
            spans: attempts.values().cloned().collect(),
            link: None,
            duration_ms: None,
        });
    }
    for repetitions in calls.values().filter(|c| c.len() >= 3) {
        output.push(Pattern {
            kind: PatternKind::RepeatedTool,
            spans: repetitions.values().cloned().collect(),
            link: None,
            duration_ms: None,
        });
    }
    output
}
