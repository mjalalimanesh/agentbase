//! Inclusive counters cover native parent/child spans only. Cross-runtime
//! instrumentation can supply a common measurement ID to deduplicate a charge.
use super::{Graph, ResourceId, Serialize, parents};
use crate::traces::{Metrics, Scope};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Total {
    pub value: Option<u64>,
    pub contributors: Vec<ResourceId>,
    pub suppressed: usize,
    pub conflicts: usize,
    pub partial: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Charges {
    pub tokens: Total,
    pub cpu_ms: Total,
    pub cost_micros_usd: Total,
}

fn count(graph: &Graph, mut partial: bool, get: fn(&Metrics) -> Option<u64>) -> Total {
    let parents = parents(graph);
    let mut measurements = BTreeMap::new();
    let mut reports = BTreeMap::new();
    let mut disputed = BTreeSet::new();
    for s in &graph.spans {
        for m in &s.measurements {
            if let Some(value) = get(&m.values) {
                if let Some(prior) = measurements.insert(&m.id, (m.scope, value))
                    && prior != (m.scope, value)
                {
                    disputed.insert(&m.id);
                }
                reports.insert(&s.id, (&m.id, m.scope, value));
            }
        }
    }
    let mut covered = BTreeSet::new();
    let mut selected = BTreeMap::new();
    let mut nested = BTreeMap::<_, BTreeMap<_, _>>::new();
    // For a given field, take the outermost inclusive report. A child that
    // appears again in a sibling provider export must not be counted twice.
    for span in &graph.spans {
        let mut scope = None;
        let mut parent = parents.get(&span.id);
        while let Some(id) = parent {
            if let Some(&(measurement, Scope::Inclusive, _)) = reports.get(id)
                && !disputed.contains(measurement)
            {
                scope = Some(measurement);
            }
            parent = parents.get(id);
        }
        let report = reports.get(&span.id).copied();
        if let Some(outer) = scope {
            if let Some((id, inner_scope, value)) = report {
                if id != outer {
                    covered.insert(id);
                }
                // Direct counts provide a lower bound for an inclusive total.
                if inner_scope == Scope::Direct && !disputed.contains(id) {
                    nested.entry(outer).or_default().insert(id, value);
                }
            }
        } else if let Some((id, _, value)) = report
            && !disputed.contains(id)
        {
            selected.entry(id).or_insert((&span.id, value));
        } else {
            partial = true;
        }
    }
    for (id, children) in nested {
        if let Some((_, total)) = measurements.get(id)
            && children.values().sum::<u64>() > *total
        {
            disputed.insert(id);
        }
    }
    // An ID repeated on a parent and its descendants is one report. If the
    // same ID is also covered elsewhere its attribution is ambiguous.
    for id in covered {
        selected.remove(id);
    }
    selected.retain(|id, _| !disputed.contains(id));
    let value = (!selected.is_empty()).then(|| selected.values().map(|(_, v)| v).sum::<u64>());
    let contributors = selected.values().map(|(id, _)| (*id).clone()).collect();
    Total {
        value,
        contributors,
        suppressed: reports.len() - selected.len(),
        conflicts: disputed.len(),
        partial: partial || !disputed.is_empty() || value.is_none(),
    }
}

pub(super) fn compute(graph: &Graph, partial: bool) -> Charges {
    Charges {
        tokens: count(graph, partial, |m| m.tokens),
        cpu_ms: count(graph, partial, |m| m.cpu_ms),
        cost_micros_usd: count(graph, partial, |m| m.cost_micros_usd),
    }
}
