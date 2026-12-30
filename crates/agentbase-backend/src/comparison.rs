//! Compare observations without asserting execution or the cause of a change.
use crate::history::{RecordedResource, Snapshot};
use crate::model::{ContentId, ResourceId, RevisionId};
use crate::registry::Runtime;
use crate::settings::{Policy, Rule};
use crate::storage::StoreError;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub before_at: u64,
    pub after_at: u64,
    pub incomplete: bool,
    pub changes: Vec<Change>,
    pub configuration_changes: Option<Vec<crate::configuration::Difference>>,
    pub permission_changes: Option<Vec<PermissionChange>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionChange {
    pub rule: Rule,
    pub added: bool,
    pub review_expansion: bool,
}

// Restrict precedence to identical pattern fingerprints. Similar-looking
// text, overlapping globs and runtime enforcement all remain unknown.
fn strongest(rules: &BTreeSet<Rule>) -> BTreeMap<&ResourceId, &Rule> {
    let mut result = BTreeMap::new();
    for rule in rules {
        let current = result.entry(&rule.id).or_insert(rule);
        // The declared ordering is Allow < Ask < Deny.
        if rule.policy > current.policy {
            *current = rule;
        }
    }
    result
}

pub(crate) fn compare_permissions(
    before: &Snapshot,
    after: &Snapshot,
) -> Option<Vec<PermissionChange>> {
    let old = &before.permissions.as_ref()?.rules;
    let new = &after.permissions.as_ref()?.rules;
    let prior = strongest(old);
    let next = strongest(new);
    Some(
        old.symmetric_difference(new)
            .map(|rule| {
                let added = new.contains(rule);
                let earlier = prior.get(&rule.id).copied();
                let later = next.get(&rule.id).copied();
                // Mark one row for a possible expansion. In particular,
                // replacing an ask with a deny does not widen access.
                let new_allow =
                    later.is_some_and(|n| n.policy == Policy::Allow && !old.contains(n));
                let review_expansion = if added {
                    new_allow
                        && later == Some(rule)
                        && earlier.is_none_or(|o| o.policy != Policy::Allow)
                } else {
                    !new_allow
                        && earlier == Some(rule)
                        && rule.policy != Policy::Allow
                        && later.is_none_or(|n| n.policy < rule.policy)
                };
                PermissionChange {
                    added,
                    rule: rule.clone(),
                    review_expansion,
                }
            })
            .collect(),
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: ChangeKind,
    pub before: Option<Reference>,
    pub after: Option<Reference>,
    pub affected: BTreeSet<Runtime>,
    pub new_consumers: BTreeSet<Runtime>,
    pub scripts_added: bool,
}

#[derive(Debug, Serialize)]
pub struct Reference {
    pub id: ResourceId,
    pub revision: RevisionId,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    NewlyObserved,
    NoLongerObserved,
    PossibleMove,
    ContentChanged,
    ConsumersChanged,
    LayoutChanged,
}

impl From<&RecordedResource> for Reference {
    fn from(value: &RecordedResource) -> Self {
        Self {
            id: value.id.clone(),
            revision: value.revision.clone(),
        }
    }
}

impl Change {
    fn new(
        kind: ChangeKind,
        before: Option<&RecordedResource>,
        after: Option<&RecordedResource>,
    ) -> Self {
        let runtimes = |value: Option<&RecordedResource>| -> BTreeSet<_> {
            value
                .into_iter()
                .flat_map(|item| item.consumers.iter().map(|c| c.runtime))
                .collect()
        };
        let prior = runtimes(before);
        let next = runtimes(after);
        Self {
            kind,
            before: before.map(Reference::from),
            after: after.map(Reference::from),
            affected: prior.union(&next).copied().collect(),
            new_consumers: next.difference(&prior).copied().collect(),
            scripts_added: after.is_some_and(|r| r.has_scripts)
                && !before.is_some_and(|r| r.has_scripts),
        }
    }
}

fn unique_content(snapshot: &Snapshot) -> BTreeMap<&ContentId, Option<&RecordedResource>> {
    let mut index = BTreeMap::new();
    for resource in &snapshot.resources {
        index
            .entry(&resource.content_id)
            .and_modify(|v| *v = None)
            .or_insert(Some(resource));
    }
    index
}

pub fn compare(before: &Snapshot, after: &Snapshot) -> Result<Comparison, StoreError> {
    if before.workspace != after.workspace {
        return Err(StoreError::WrongWorkspace);
    }
    let mut remaining: BTreeMap<_, _> = after.resources.iter().map(|r| (&r.id, r)).collect();
    let prior_ids: BTreeSet<_> = before.resources.iter().map(|r| &r.id).collect();
    let prior_content = unique_content(before);
    let next_content = unique_content(after);
    let mut changes = Vec::new();
    for old in &before.resources {
        if let Some(new) = remaining.remove(&old.id) {
            if new == old {
                continue;
            }
            let kind = if new.revision != old.revision {
                ChangeKind::ContentChanged
            } else if new.consumers != old.consumers {
                ChangeKind::ConsumersChanged
            } else {
                ChangeKind::LayoutChanged
            };
            changes.push(Change::new(kind, Some(old), Some(new)));
        } else if prior_content[&old.content_id].is_some()
            && let Some(Some(new)) = next_content.get(&old.content_id)
            && !prior_ids.contains(&new.id)
        {
            // A unique equal-content pair is suggestive, not a verified rename.
            remaining.remove(&new.id);
            changes.push(Change::new(ChangeKind::PossibleMove, Some(old), Some(new)));
        } else {
            changes.push(Change::new(ChangeKind::NoLongerObserved, Some(old), None));
        }
    }
    for new in remaining.into_values() {
        changes.push(Change::new(ChangeKind::NewlyObserved, None, Some(new)));
    }
    Ok(Comparison {
        before_at: before.observed_at,
        after_at: after.observed_at,
        incomplete: before.incomplete() || after.incomplete(),
        changes,
        configuration_changes: crate::configuration::differences(before, after),
        permission_changes: compare_permissions(before, after),
    })
}
