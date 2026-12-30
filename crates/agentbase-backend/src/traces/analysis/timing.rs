use super::{Graph, LinkKind, ResourceId, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanTime {
    pub span: ResourceId,
    pub duration_ms: Option<u64>,
    pub self_ms: Option<u64>,
    pub repeated_call: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Uncovered {
    pub after: ResourceId,
    pub before: ResourceId,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timing {
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
    pub elapsed_ms: Option<u64>,
    pub covered_ms: Option<u64>,
    pub uncovered: Vec<Uncovered>,
    pub summed_work_ms: Option<u64>,
    pub spans: Vec<SpanTime>,
    pub partial: bool,
}

type Window = (u64, u64);

fn union(mut intervals: Vec<Window>) -> u64 {
    intervals.sort_unstable();
    let mut end = 0;
    let mut total = 0;
    for (a, b) in intervals {
        total += b.saturating_sub(end.max(a));
        end = end.max(b);
    }
    total
}

// Keep the actual boundary spans so an investigator can inspect both sides.
// These are holes between complete intervals, never estimates of waiting time.
fn uncovered(windows: &BTreeMap<&ResourceId, Window>) -> Vec<Uncovered> {
    let mut ordered: Vec<_> = windows.iter().map(|(&id, &(a, b))| (a, b, id)).collect();
    ordered.sort_unstable();
    let Some(&(_, mut end, mut last)) = ordered.first() else {
        return vec![];
    };
    let mut gaps = Vec::new();
    for (a, b, id) in ordered.into_iter().skip(1) {
        if end < a {
            gaps.push(Uncovered {
                after: last.clone(),
                before: id.clone(),
                start_ms: end,
                end_ms: a,
            });
        }
        if b > end {
            last = id;
            end = b;
        }
    }
    gaps
}

pub(super) fn compute(graph: &Graph, mut partial: bool) -> Timing {
    let mut children = BTreeMap::<_, BTreeSet<_>>::new();
    for edge in graph.relationships.iter().filter(|e| {
        e.carries_work()
            && matches!(
                e.link.kind,
                LinkKind::Parent | LinkKind::Delegation | LinkKind::Handoff
            )
    }) {
        if let Some(to) = &edge.link.to {
            children.entry(&edge.link.from).or_default().insert(to);
        }
    }
    let mut windows = BTreeMap::new();
    for s in &graph.spans {
        if let (Some(a), Some(b)) = (s.start_ms, s.end_ms)
            && a <= b
        {
            windows.insert(&s.id, (a, b));
        } else {
            partial = true;
        }
    }
    let start_ms = windows.values().map(|p| p.0).min();
    let end_ms = windows.values().map(|p| p.1).max();
    let elapsed_ms = start_ms.zip(end_ms).map(|(a, b)| b - a);
    let uncovered = uncovered(&windows);
    let missing: u64 = uncovered.iter().map(|g| g.end_ms - g.start_ms).sum();
    let covered_ms = elapsed_ms.map(|elapsed| elapsed - missing);
    let mut calls = BTreeMap::new();
    let mut conflicts = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for s in &graph.spans {
        if let Some(id) = &s.call
            && let Some(prior) = calls.insert(id, windows.get(&s.id))
            && prior != windows.get(&s.id)
        {
            conflicts.insert(id);
            partial = true;
        }
    }
    let spans: Vec<_> = graph
        .spans
        .iter()
        .map(|s| {
            let self_ms = windows.get(&s.id).map(|&(a, b)| {
                // Clip every observed child to the parent and subtract the union
                // once. Two parallel siblings may legitimately both contribute.
                let mut nested = BTreeSet::new();
                let mut pending = vec![&s.id];
                while let Some(current) = pending.pop() {
                    if let Some(next) = children.get(current) {
                        pending.extend(next.iter().copied().filter(|id| nested.insert(*id)));
                    }
                }
                let intervals = nested
                    .into_iter()
                    .filter_map(|id| windows.get(id))
                    .filter_map(|&(c, d)| {
                        let (lo, hi) = (c.max(a), d.min(b));
                        (lo < hi).then_some((lo, hi))
                    })
                    .collect();
                (b - a) - union(intervals)
            });
            let repeated_call = s
                .call
                .as_ref()
                .is_some_and(|id| conflicts.contains(id) || !seen.insert(id));
            SpanTime {
                span: s.id.clone(),
                duration_ms: s.duration(),
                self_ms: self_ms.filter(|_| !repeated_call),
                repeated_call,
            }
        })
        .collect();
    let total = spans.iter().filter_map(|s| s.self_ms).sum::<u64>();
    let summed_work_ms =
        (spans.iter().any(|s| s.self_ms.is_some()) && total < (1u64 << 53)).then_some(total);
    Timing {
        start_ms,
        end_ms,
        elapsed_ms,
        covered_ms,
        uncovered,
        summed_work_ms,
        spans,
        partial: partial || summed_work_ms.is_none(),
    }
}
