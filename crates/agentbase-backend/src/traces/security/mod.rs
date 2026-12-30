//! Compare reported grants and use only along explicit, resolved transfers.
//! A security signal suggests investigation. It never asserts compromise.
mod incidents;
use super::{Capability, Graph, LinkKind, LinkState, Severity};
use crate::model::ResourceId;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    UnexpectedExpansion,
    ExpansionUsed,
    UseOutsideGrant,
    SensitiveCombination,
    UnreviewedDelegation,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub link: ResourceId,
    pub parent: ResourceId,
    pub child: ResourceId,
    pub expanded: Option<BTreeSet<Capability>>,
    pub unexpected: Option<BTreeSet<Capability>>,
    pub exercised: Option<BTreeSet<Capability>>,
    pub outside_grant: Option<BTreeSet<Capability>>,
    pub severity: Option<Severity>,
    pub risks: Vec<Risk>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incident {
    pub id: ResourceId,
    pub severity: Severity,
    pub anchors: BTreeSet<ResourceId>,
    pub transfers: BTreeSet<ResourceId>,
    pub findings: BTreeSet<ResourceId>,
    pub downstream: BTreeSet<ResourceId>,
    pub paths: BTreeSet<ResourceId>,
    pub partial: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Security {
    pub transfers: Vec<Transfer>,
    pub incidents: Vec<Incident>,
    pub unresolved_findings: Vec<ResourceId>,
}

type Set = BTreeSet<Capability>;

fn difference(a: Option<&Set>, b: Option<&Set>) -> Option<Set> {
    a.zip(b)
        .map(|(left, right)| left.difference(right).copied().collect())
}

fn present(set: &Option<Set>) -> bool {
    set.as_ref().is_some_and(|s| !s.is_empty())
}

pub fn assess(graph: &Graph) -> Security {
    use Capability::*;
    use Risk::*;
    let spans: BTreeMap<_, _> = graph.spans.iter().map(|s| (&s.id, s)).collect();
    let mut transfers = Vec::new();
    for e in &graph.relationships {
        if e.state != LinkState::Recorded
            || !matches!(e.link.kind, LinkKind::Delegation | LinkKind::Handoff)
        {
            continue;
        }
        let Some(parent) = spans.get(&e.link.from) else {
            continue;
        };
        let Some(child) = e.link.to.as_ref().and_then(|to| spans.get(to)) else {
            continue;
        };
        let expanded = difference(child.grants.as_ref(), parent.grants.as_ref());
        let unexpected = difference(expanded.as_ref(), e.link.expected_grants.as_ref());
        let outside_grant = difference(child.used.as_ref(), child.grants.as_ref());
        let exercised = expanded
            .as_ref()
            .zip(child.used.as_ref())
            .map(|(expanded, used)| expanded.intersection(used).copied().collect::<Set>());
        let mut risks = vec![];
        if present(&unexpected) {
            risks.push(UnexpectedExpansion);
            if unexpected
                .as_ref()
                .zip(exercised.as_ref())
                .is_some_and(|(a, b)| !a.is_disjoint(b))
            {
                risks.push(ExpansionUsed);
            }
        }
        if present(&outside_grant) {
            risks.push(UseOutsideGrant);
        }
        if child
            .used
            .as_ref()
            .is_some_and(|s| s.contains(&Network) && s.contains(&Secrets))
        {
            risks.push(SensitiveCombination);
        }
        if e.link.expected_grants.is_none()
            && expanded.as_ref().is_some_and(|s| {
                s.iter()
                    .any(|c| matches!(c, Admin | Delegate | Shell | Secrets | OutsideProject))
            })
        {
            risks.push(UnreviewedDelegation);
        }
        let severity = if risks.is_empty() {
            None
        } else if risks
            .iter()
            .any(|r| matches!(r, ExpansionUsed | UseOutsideGrant | SensitiveCombination))
        {
            Some(Severity::High)
        } else {
            Some(Severity::Medium)
        };
        transfers.push(Transfer {
            link: e.link.id.clone(),
            parent: parent.id.clone(),
            child: child.id.clone(),
            expanded,
            unexpected,
            exercised,
            outside_grant,
            severity,
            risks,
        });
    }
    let unresolved_findings = graph
        .findings
        .iter()
        .filter(|f| !spans.contains_key(&f.span))
        .map(|f| f.id.clone())
        .collect();
    let incidents = incidents::correlate(graph, &transfers);
    Security {
        transfers,
        incidents,
        unresolved_findings,
    }
}
