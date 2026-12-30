//! Group signals on the same span or a directed path between signalled spans.
//! Two unrelated upstream failures sharing a consumer do not form an incident.
use super::{Graph, Incident, LinkState, ResourceId, Severity, Transfer};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Next<'a> = BTreeMap<&'a ResourceId, Vec<(&'a ResourceId, &'a ResourceId)>>;

fn visit<'a>(
    next: &Next<'a>,
    start: &'a ResourceId,
) -> (BTreeSet<&'a ResourceId>, BTreeSet<&'a ResourceId>) {
    let mut seen = BTreeSet::from([start]);
    let mut edges = BTreeSet::new();
    let mut pending = VecDeque::from([start]);
    while let Some(id) = pending.pop_front() {
        for &(to, edge) in next.get(id).into_iter().flatten() {
            if seen.insert(to) {
                edges.insert(edge);
                pending.push_back(to);
            }
        }
    }
    (seen, edges)
}

pub(super) fn correlate(graph: &Graph, transfers: &[Transfer]) -> Vec<Incident> {
    let mut next = Next::new();
    let mut partial = !graph.gaps.is_empty()
        || graph
            .spans
            .iter()
            .any(|s| !s.gaps.is_empty() || s.end_ms.is_none());
    for edge in &graph.relationships {
        if edge.carries_work()
            && let Some(to) = edge.link.to.as_ref()
        {
            next.entry(&edge.link.from)
                .or_default()
                .push((to, &edge.link.id));
        }
        partial |= edge.state == LinkState::Unresolved || edge.timing_mismatch;
    }
    let spans: BTreeSet<_> = graph.spans.iter().map(|s| &s.id).collect();
    let mut marked = BTreeMap::new();
    for t in transfers {
        if let Some(severity) = t.severity {
            marked
                .entry(&t.child)
                .and_modify(|s: &mut Severity| *s = severity.max(*s))
                .or_insert(severity);
        }
    }
    for f in &graph.findings {
        if spans.contains(&f.span) {
            marked
                .entry(&f.span)
                .and_modify(|s| *s = f.severity.max(*s))
                .or_insert(f.severity);
        }
    }
    let mut groups: Next = Next::new();
    let mut scope = BTreeMap::new();
    for &id in marked.keys() {
        let (downstream, paths) = visit(&next, id);
        for &related in &downstream {
            if id != related && marked.contains_key(related) {
                groups.entry(id).or_default().push((related, id));
                groups.entry(related).or_default().push((id, related));
            }
        }
        scope.insert(id, (downstream, paths));
    }
    let mut incidents = vec![];
    let mut seen = BTreeSet::new();
    for &root in marked.keys() {
        if seen.contains(root) {
            continue;
        }
        let (seeds, _) = visit(&groups, root);
        let mut downstream = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut severity = Severity::Low;
        for &id in &seeds {
            seen.insert(id);
            severity = severity.max(marked[id]);
            let (work, links) = &scope[id];
            downstream.extend(
                work.iter()
                    .filter(|d| !seeds.contains(**d))
                    .map(|d| (*d).clone()),
            );
            paths.extend(links.iter().map(|d| (*d).clone()));
        }
        let findings = graph
            .findings
            .iter()
            .filter(|f| seeds.contains(&f.span))
            .map(|f| f.id.clone())
            .collect();
        let reviewed = transfers
            .iter()
            .filter(|t| t.severity.is_some() && seeds.contains(&t.child))
            .map(|t| t.link.clone())
            .collect();
        let mut identity = vec![b"incident/v1".as_slice(), graph.id.as_str().as_bytes()];
        identity.extend(seeds.iter().map(|s| s.as_str().as_bytes()));
        incidents.push(Incident {
            id: ResourceId::derive(&identity),
            severity,
            anchors: seeds.into_iter().cloned().collect(),
            transfers: reviewed,
            findings,
            downstream,
            paths,
            partial,
        });
    }
    incidents.sort_by_key(|incident| std::cmp::Reverse(incident.severity));
    incidents
}
