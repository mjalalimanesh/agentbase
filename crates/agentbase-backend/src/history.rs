//! Persistence receives only this projection. Raw bodies, names, diagnostic
//! paths and free-form metadata never enter SQLite.
pub(crate) mod changes;
use crate::activity::{Consent, consent};
use crate::inventory::{Inventory, Reason};
use crate::model::{ContentId, ResourceId, RevisionId, Workspace};
use crate::registry::Runtime;
use crate::settings::{Layer, Rule, SettingsReport, Status};
use crate::storage::{Store, StoreError};
pub use changes::{ChangeKind, HistoryCoverage, SnapshotChange};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    LocalFilesystem,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    Project,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sensitivity {
    PrivateMetadata,
}

pub const MAX_SNAPSHOTS: usize = 50;
pub const MAX_AGE_MS: u64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: u32,
    pub origin: Origin,
    pub scope: Scope,
    pub sensitivity: Sensitivity,
    pub workspace: Workspace,
    pub observed_at: u64,
    pub resources: Vec<RecordedResource>,
    pub gaps: Vec<Reason>,
    #[serde(default)]
    pub permissions: Option<PermissionSnapshot>,
    #[serde(default)]
    pub configuration: Option<crate::configuration::Configuration>,
    #[serde(default)]
    pub findings: Option<Vec<crate::health::Issue>>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedResource {
    pub id: ResourceId,
    pub revision: RevisionId,
    pub content_id: ContentId,
    pub consumers: Vec<RecordedConsumer>,
    pub has_scripts: bool,
    pub has_assets: bool,
    pub has_references: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedConsumer {
    pub runtime: Runtime,
    pub shared: bool,
    pub path_id: ResourceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: i64,
    pub observed_at: u64,
    pub resources: usize,
    pub incomplete: bool,
    pub comparable: bool,
}

impl From<&Inventory> for Snapshot {
    fn from(scan: &Inventory) -> Self {
        let resources = scan
            .skills
            .iter()
            .map(|skill| {
                let resource = &skill.resource;
                RecordedResource {
                    id: resource.id.clone(),
                    revision: resource.revision.clone(),
                    content_id: skill.content_id.clone(),
                    consumers: resource
                        .consumers
                        .iter()
                        .map(|c| RecordedConsumer {
                            runtime: c.runtime,
                            shared: c.shared,
                            path_id: scan.workspace.resource(&c.path),
                        })
                        .collect(),
                    has_scripts: skill.has_scripts,
                    has_assets: skill.has_assets,
                    has_references: skill.has_references,
                }
            })
            .collect();
        Self {
            version: 1,
            origin: Origin::LocalFilesystem,
            scope: Scope::Project,
            sensitivity: Sensitivity::PrivateMetadata,
            workspace: scan.workspace.clone(),
            observed_at: scan.observed_at,
            resources,
            permissions: None,
            configuration: None,
            findings: None,
            gaps: scan.gaps.iter().map(|g| g.reason).collect(),
            truncated: scan.truncated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionSnapshot {
    pub rules: BTreeSet<Rule>,
    pub incomplete: bool,
}

impl Snapshot {
    /// Only project and project-local declarations belong to this history.
    /// In particular, never pull a user's global permissions into every project.
    pub fn with_permissions(mut self, report: &SettingsReport) -> Self {
        let mut rules = BTreeSet::new();
        let mut incomplete = false;
        for source in report.sources.iter().filter(|s| s.layer != Layer::User) {
            incomplete |= !matches!(source.status, Status::Parsed | Status::Missing);
            rules.extend(source.rules.iter().cloned());
        }
        self.permissions = Some(PermissionSnapshot { rules, incomplete });
        self
    }

    pub fn incomplete(&self) -> bool {
        self.truncated
            || !self.gaps.is_empty()
            || self.configuration.as_ref().is_some_and(|c| c.incomplete)
            || self.permissions.as_ref().is_some_and(|p| p.incomplete)
    }
}

pub(crate) fn prune(tx: &Transaction<'_>, now: u64) -> Result<(), StoreError> {
    tx.execute(
        "DELETE FROM snapshots WHERE observed_at < ?1 OR id IN
                (SELECT id FROM snapshots ORDER BY id DESC LIMIT -1 OFFSET ?2)",
        params![now.saturating_sub(MAX_AGE_MS), MAX_SNAPSHOTS],
    )?;
    Ok(())
}

impl Store {
    pub fn save(&mut self, snapshot: &Snapshot) -> Result<Summary, StoreError> {
        self.save_observations(snapshot, None)
    }

    pub(crate) fn save_observations(
        &mut self,
        snapshot: &Snapshot,
        linked: Option<(&Snapshot, &ResourceId, Consent)>,
    ) -> Result<Summary, StoreError> {
        if snapshot.workspace != self.workspace {
            return Err(StoreError::WrongWorkspace);
        }
        if snapshot.version != 1 {
            return Err(StoreError::Schema);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO snapshots(observed_at, resources, incomplete, payload) VALUES (?1,?2,?3,?4)",
            params![snapshot.observed_at, snapshot.resources.len(), snapshot.incomplete(), serde_json::to_string(snapshot)?])?;
        let id = tx.last_insert_rowid();
        changes::record(&tx, id, snapshot)?;
        if let Some((projection, checkout, grant)) = linked {
            if !grant.enabled || !grant.connections || consent(&tx)? != grant {
                return Err(StoreError::ConsentRequired);
            }
            tx.execute(
                "INSERT INTO worktree_snapshots(snapshot_id, checkout, payload) VALUES (?1,?2,?3)",
                params![id, checkout.as_str(), serde_json::to_string(projection)?],
            )?;
        }
        prune(&tx, snapshot.observed_at)?;
        tx.commit()?;
        Ok(Summary {
            id,
            observed_at: snapshot.observed_at,
            resources: snapshot.resources.len(),
            incomplete: snapshot.incomplete(),
            comparable: linked.is_some(),
        })
    }

    pub fn list(&mut self, now: u64) -> Result<Vec<Summary>, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune(&tx, now)?;
        let rows = tx
            .prepare(
                "SELECT id, observed_at, resources, incomplete, w.snapshot_id IS NOT NULL
                FROM snapshots LEFT JOIN worktree_snapshots w ON w.snapshot_id=snapshots.id ORDER BY id DESC",
            )?
            .query_map([], |row| {
                Ok(Summary {
                    id: row.get(0)?,
                    observed_at: row.get(1)?,
                    resources: row.get(2)?,
                    incomplete: row.get(3)?,
                    comparable: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit()?;
        Ok(rows)
    }

    pub fn load(&mut self, id: i64, now: u64) -> Result<Snapshot, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune(&tx, now)?;
        let payload: Option<String> = tx
            .query_row("SELECT payload FROM snapshots WHERE id=?1", [id], |row| {
                row.get(0)
            })
            .optional()?;
        tx.commit()?;
        let snapshot: Snapshot = serde_json::from_str(&payload.ok_or(StoreError::Missing)?)?;
        if snapshot.version != 1 {
            return Err(StoreError::Schema);
        }
        if snapshot.workspace != self.workspace {
            return Err(StoreError::WrongWorkspace);
        }
        Ok(snapshot)
    }

    pub fn purge_history(&mut self, through: i64) -> Result<usize, StoreError> {
        Ok(self
            .conn
            .execute("DELETE FROM snapshots WHERE id <= ?1", [through])?)
    }
}
