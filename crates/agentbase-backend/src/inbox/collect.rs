use super::{
    rules::{self, Hit},
    *,
};
use crate::{
    activity::Activity,
    health,
    history::{ChangeKind, Snapshot, SnapshotChange},
};
use std::collections::BTreeMap;

struct Index<'a> {
    root: ResourceId,
    groups: BTreeMap<ResourceId, Group>,
    activity: &'a Activity,
}

impl Group {
    fn new(id: ResourceId, rule: Rule, issue: Option<&Issue>, at: u64) -> Self {
        let (severity, confidence, experimental) = rule.rating(issue);
        let revision = id.revision(b"group/v1");
        Self {
            id,
            stamp: revision.clone(),
            revision,
            rule,
            category: rule.category(),
            severity,
            confidence,
            experimental,
            runtime: issue.and_then(|i| i.runtime),
            session: None,
            tool: None,
            snapshot_id: None,
            issue: issue.cloned(),
            history: None,
            first_at: at,
            latest_at: at,
            count: 0,
            examples: vec![],
            review: Review::default(),
            notify: false,
        }
    }
}

impl Index<'_> {
    fn id(&self, key: &impl Serialize) -> ResourceId {
        ResourceId::derive(&[
            self.root.as_str().as_bytes(),
            &serde_json::to_vec(key).expect("inbox identity"),
        ])
    }
    fn record(&mut self, hit: Hit<'_>) {
        let e = &hit.event.event;
        // A separate earlier access is weaker evidence than indicators on the
        // transfer itself. Keep the two scopes separate, including exceptions.
        let indirect = hit.rule == Rule::PossibleExposure && hit.related.is_some();
        let id = self.id(&(
            hit.rule,
            indirect,
            &e.session.id,
            e.tool,
            hit.event.snapshot_id,
            hit.issue,
        ));
        let group = self.groups.entry(id.clone()).or_insert_with(|| {
            let mut g = Group::new(id, hit.rule, hit.issue, e.received_at);
            if indirect {
                g.severity = Severity::Medium;
            }
            g.session = Some(e.session.id.clone());
            g.runtime = Some(e.session.runtime);
            g.tool = e.tool;
            g.snapshot_id = hit.event.snapshot_id;
            g
        });
        group.first_at = group.first_at.min(e.received_at);
        group.latest_at = group
            .latest_at
            .max(e.received_at)
            .max(hit.result.map_or(0, |e| e.event.received_at));
        group.count += 1;
        let row = Occurrence {
            event: hit.event.into(),
            related: hit.related.map(Into::into),
            result: hit.result.map(Into::into),
        };
        // Bind each group to every receipt, including evidence outside the display limit.
        group.revision = group
            .id
            .revision(&serde_json::to_vec(&(&group.revision, &row)).expect("typed citation"));
        if group.examples.len() == EXAMPLES {
            group.examples.remove(0);
        }
        group.examples.push(row);
    }

    fn change(&mut self, change: SnapshotChange) {
        let rule = match change.kind {
            ChangeKind::Permission => Rule::AccessExpansion,
            ChangeKind::ExecutableHook => Rule::HookChange,
        };
        let id = self.id(&(rule, &change));
        let mut group = Group::new(id.clone(), rule, None, change.after_at);
        group.runtime = Some(change.runtime);
        group.snapshot_id = Some(change.after);
        group.count = change.count;
        if change.partial {
            group.confidence = Confidence::Low;
        }
        group.history = Some(change);
        self.groups.insert(id, group);
    }

    fn current(&mut self, report: &health::Report) {
        for f in &report.findings {
            let issue = Issue::from(f);
            let id = self.id(&(Rule::Configuration, &issue));
            let group = self.groups.entry(id.clone()).or_insert_with(|| {
                Group::new(id, Rule::Configuration, Some(&issue), report.observed_at)
            });
            group.count += 1;
            group.revision = group.id.revision(&group.count.to_be_bytes());
        }
    }

    fn sessions(&mut self, snapshots: &BTreeMap<i64, Snapshot>) {
        let mut sessions = BTreeMap::<&SessionId, Vec<&Entry>>::new();
        for e in &self.activity.entries {
            sessions.entry(&e.event.session.id).or_default().push(e);
        }
        for s in &self.activity.sessions {
            if let Some(entries) = sessions.remove(&s.session.id) {
                rules::evaluate(entries, s.status, snapshots, |hit| self.record(hit));
            }
        }
    }
}

pub(super) fn collect(
    workspace: &Workspace,
    activity: &Activity,
    snapshots: &BTreeMap<i64, Snapshot>,
    changes: Vec<SnapshotChange>,
    current: Option<&health::Report>,
) -> Vec<Group> {
    let mut index = Index {
        root: workspace.resource("inbox/v1"),
        groups: BTreeMap::new(),
        activity,
    };
    if let Some(report) = current {
        index.current(report);
    }
    for change in changes {
        index.change(change);
    }
    index.sessions(snapshots);
    index.groups.into_values().collect()
}

pub(super) fn summarize(groups: &mut Vec<Group>, preferences: &Preferences, now: u64) -> Summary {
    let mut summary = Summary {
        total: groups.len(),
        omitted: groups.len().saturating_sub(MAX_GROUPS),
        ..Summary::default()
    };
    for g in groups.iter_mut() {
        if !g.review.active() {
            continue;
        }
        g.notify = g.session.is_some()
            && (!g.experimental || preferences.experimental)
            && preferences.allows(g.category, g.severity, now);
        summary.notifications += usize::from(g.notify);
        summary.open += 1;
        summary.high += usize::from(g.severity == Severity::High);
        match g.category {
            Category::Security => summary.security += 1,
            Category::Failure => summary.failed += 1,
            Category::Blocked => summary.blocked += 1,
            Category::Milestone => summary.milestones += 1,
        }
    }
    groups.sort_by_key(|g| {
        (
            !g.review.active(),
            g.severity,
            std::cmp::Reverse(g.latest_at),
            g.rule,
        )
    });
    if groups.len() > MAX_GROUPS {
        // Preserve the destination of every cross-project link even when the
        // project scan adds hundreds of higher-priority current-file findings.
        let mut keep = preview(groups)
            .map(|g| g.id.clone())
            .collect::<BTreeSet<_>>();
        keep.extend(
            groups
                .iter()
                .filter(|g| g.notify)
                .take(NOTICES)
                .map(|g| g.id.clone()),
        );
        let mut remaining = MAX_GROUPS.saturating_sub(keep.len());
        groups.retain(|g| {
            if keep.contains(&g.id) {
                return true;
            }
            if remaining == 0 {
                return false;
            }
            remaining -= 1;
            true
        });
    }
    summary
}

/// The full list and each individual filter are independently bounded.
/// Preserve the global severity and recency order established in summarize.
pub(super) fn preview(groups: &[Group]) -> impl Iterator<Item = &Group> {
    let mut totals = BTreeMap::<Category, usize>::new();
    groups.iter().filter(move |g| {
        if !g.review.active() || g.rule == Rule::Configuration {
            return false;
        }
        let n = totals.entry(g.category).or_default();
        *n += 1;
        *n <= PER_CATEGORY
    })
}
