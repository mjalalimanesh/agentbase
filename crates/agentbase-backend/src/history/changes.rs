//! Bounded project change summaries. Never re-scan files, infer runtime use,
//! or attribute a writer when displaying a saved pair in the inbox.
use super::Snapshot;
use crate::{
    comparison::compare_permissions,
    configuration::differences,
    model::{ResourceId, Workspace},
    registry::Runtime,
    storage::StoreError,
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const EXAMPLES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Permission,
    ExecutableHook,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotChange {
    pub kind: ChangeKind,
    pub runtime: Runtime,
    pub before: i64,
    pub after: i64,
    pub before_at: u64,
    pub after_at: u64,
    pub partial: bool,
    pub count: usize,
    pub references: Vec<ResourceId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    workspace: Workspace,
    partial: bool,
    groups: Vec<SnapshotChange>,
}

/// Compare adjacent saves only. Pairs are never synthesized across a deletion.
pub(super) fn record(tx: &Transaction<'_>, newer: i64, after: &Snapshot) -> Result<(), StoreError> {
    let prior: Option<(i64, String)> = tx
        .query_row(
            "SELECT id,payload FROM snapshots WHERE id < ?1 ORDER BY id DESC LIMIT 1",
            [newer],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((older, payload)) = prior else {
        return Ok(());
    };
    let before: Snapshot = serde_json::from_str(&payload)?;
    if before.version != 1 {
        return Err(StoreError::Schema);
    }
    if before.workspace != after.workspace {
        return Err(StoreError::WrongWorkspace);
    }
    if before.observed_at > after.observed_at {
        return Ok(());
    }

    let mut facts: BTreeMap<(Runtime, ChangeKind), BTreeSet<ResourceId>> = BTreeMap::new();
    let mut add = |runtime, kind, reference| {
        facts.entry((runtime, kind)).or_default().insert(reference);
    };
    // Never interpret a missing rule in an invalid permission source as a
    // deliberate removal. Inspect supported sources separately from skills.
    if let (Some(a), Some(b)) = (&before.permissions, &after.permissions)
        && !a.incomplete
        && !b.incomplete
        && let Some(rows) = compare_permissions(&before, after)
    {
        for row in rows.into_iter().filter(|row| row.review_expansion) {
            add(Runtime::ClaudeCode, ChangeKind::Permission, row.rule.id);
        }
    }
    if let (Some(a), Some(b)) = (&before.configuration, &after.configuration)
        && let Some(rows) = differences(&before, after)
    {
        for row in rows {
            if (a.incomplete || b.incomplete) && (row.before.is_none() || row.after.is_none()) {
                continue;
            }
            let Some(fact) = row.after.as_ref().or(row.before.as_ref()) else {
                continue;
            };
            if row.executable {
                add(fact.runtime, ChangeKind::ExecutableHook, row.id);
            } else if row.review_expansion {
                add(fact.runtime, ChangeKind::Permission, row.id);
            }
        }
    }
    let partial = before.incomplete()
        || after.incomplete()
        || before.configuration.is_none()
        || after.configuration.is_none()
        || before.permissions.is_none()
        || after.permissions.is_none();
    let groups = facts
        .into_iter()
        .map(|((runtime, kind), ids)| SnapshotChange {
            runtime,
            kind,
            before: older,
            after: newer,
            before_at: before.observed_at,
            after_at: after.observed_at,
            partial,
            count: ids.len(),
            references: ids.into_iter().take(EXAMPLES).collect(),
        })
        .collect();
    let record = Record {
        workspace: after.workspace.clone(),
        partial,
        groups,
    };
    tx.execute(
        "INSERT INTO snapshot_changes (older,newer,payload) VALUES (?1,?2,?3)",
        params![older, newer, serde_json::to_string(&record)?],
    )?;
    Ok(())
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCoverage {
    pub compared: usize,
    pub partial: usize,
    pub unavailable: usize,
}

pub(crate) fn read(
    tx: &Transaction<'_>,
    workspace: &Workspace,
) -> Result<(HistoryCoverage, Vec<SnapshotChange>), StoreError> {
    let n: usize = tx.query_row("SELECT COUNT(*) FROM snapshots", [], |row| row.get(0))?;
    let mut coverage = HistoryCoverage::default();
    let mut query = tx.prepare("SELECT older,newer,payload FROM snapshot_changes")?;
    let mut rows = query.query([])?;
    let mut changes = Vec::new();
    while let Some(row) = rows.next()? {
        let older: i64 = row.get(0)?;
        let newer: i64 = row.get(1)?;
        let record: Record = serde_json::from_str(&row.get::<_, String>(2)?)?;
        if &record.workspace != workspace {
            return Err(StoreError::WrongWorkspace);
        }
        if record.groups.len() > 4
            || record.groups.iter().any(|g| {
                g.before != older
                    || g.after != newer
                    || g.partial != record.partial
                    || g.count == 0
                    || g.references.len() != g.count.min(EXAMPLES)
                    || !matches!(g.runtime, Runtime::ClaudeCode | Runtime::Codex)
            })
        {
            return Err(StoreError::Schema);
        }
        coverage.compared += 1;
        coverage.partial += usize::from(record.partial);
        changes.extend(record.groups);
    }
    coverage.unavailable = n.saturating_sub(1).saturating_sub(coverage.compared);
    Ok((coverage, changes))
}
