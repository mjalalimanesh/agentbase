//! A cross-checkout investigation is a separate, explicit operation. It
//! never changes the workspace check on regular snapshots or session IDs.
use super::{Investigation, Selection, reconstruct, summary};
use crate::{
    activity::{
        self, Activity, SessionState, Status,
        origin::{Binding, binding},
    },
    comparison::compare,
    configuration::capture,
    history::{Snapshot, Summary},
    inventory::{self, Inventory},
    local::Project,
    model::{ProjectId, SessionId, WorktreeId},
    registry::Runtime,
    storage::{Store, StoreError},
};
use StoreError::WorktreeRequired;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktrees {
    pub subject: WorktreeId,
    pub baseline: WorktreeId,
    pub baseline_project: ProjectId,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: SessionId,
    pub runtime: Runtime,
    pub last_at: u64,
    pub gaps: u64,
}

impl Store {
    /// Keep a normal private observation and a separate, explicitly requested
    /// repository-scoped projection. Check ordinary revisions on either side
    /// of the additional pass. This detects drift but is not a filesystem lock.
    pub fn save_worktree(
        &mut self,
        project: &Project,
        home: &Path,
    ) -> Result<(Summary, Inventory), StoreError> {
        let grant = self.activity_permission().map_err(|_| WorktreeRequired)?;
        if !grant.connections || self.workspace != project.workspace {
            return Err(WorktreeRequired);
        }
        let association = binding(project).ok_or(WorktreeRequired)?;
        let common = Project {
            root: project.root.clone(),
            workspace: association.repository.clone(),
            codex_home: project.codex_home.clone(),
        };
        let sample = |p: &Project| -> Result<_, StoreError> {
            let inventory = inventory::scan(p).map_err(|_| WorktreeRequired)?;
            let snapshot = capture(p, home, &inventory).map_err(|_| WorktreeRequired)?;
            Ok((snapshot, inventory))
        };
        let (mut first, _) = sample(project)?;
        let (mut projection, _) = sample(&common)?;
        let (local, inventory) = sample(project)?;
        // Findings belong in the original project's inbox only.
        projection.findings = None;
        first.observed_at = local.observed_at;
        if local != first
            || projection.observed_at > local.observed_at
            || projection.resources.len() != local.resources.len()
            || binding(project).as_ref() != Some(&association)
        {
            return Err(StoreError::Conflict);
        }
        let receipt =
            self.save_observations(&local, Some((&projection, &association.checkout, grant)))?;
        Ok((receipt, inventory))
    }
}

struct Side<'a> {
    activity: Activity,
    store: &'a Transaction<'a>,
    binding: Binding,
}

impl<'a> Side<'a> {
    fn open(
        store: &'a Transaction<'a>,
        project: &Project,
        association: Binding,
        now: u64,
    ) -> Result<Self, StoreError> {
        let grant = activity::consent(store)?;
        if !grant.enabled || !grant.connections {
            return Err(WorktreeRequired);
        }
        let activity = activity::read(store, &project.workspace, now)?;
        Ok(Self {
            activity,
            store,
            binding: association,
        })
    }

    fn eligible(&self, state: &SessionState) -> bool {
        if !state.has_start
            || state.conflict
            || state.origin.as_ref().and_then(|o| o.checkout_id.as_ref())
                != Some(&self.binding.checkout)
        {
            return false;
        }
        let mut starts = 0;
        for row in &self.activity.entries {
            if row.event.session.id != state.session.id {
                continue;
            }
            if row.generation != self.activity.consent.generation {
                return false;
            }
            starts += usize::from(row.event.kind == activity::Kind::Started);
        }
        starts == 1
    }

    fn verify(&self, id: &SessionId) -> Result<WorktreeId, StoreError> {
        self.activity
            .sessions
            .iter()
            .find(|s| s.session.id == *id && self.eligible(s))
            .and_then(|s| s.origin.as_ref()?.worktree_id.clone())
            .ok_or(WorktreeRequired)
    }

    fn snapshot(&self, id: Option<i64>) -> Result<Option<Snapshot>, StoreError> {
        let Some(id) = id else { return Ok(None) };
        let row: Option<(String, String)> = self
            .store
            .query_row(
                "SELECT checkout, payload FROM worktree_snapshots WHERE snapshot_id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((checkout, payload)) = row else {
            return Ok(None);
        };
        if checkout != self.binding.checkout.as_str() {
            return Ok(None);
        }
        let snapshot: Snapshot = serde_json::from_str(&payload)?;
        if snapshot.workspace != self.binding.repository || snapshot.version != 1 {
            return Err(WorktreeRequired);
        }
        Ok(Some(snapshot))
    }
}

impl Store {
    /// Open only the specifically selected peer. Both databases use immediate
    /// transactions in stable order so simultaneous A vs B and B vs A reviews
    /// cannot lock one another out. Purge and revocation serialize with reads.
    fn with_peer<T>(
        &mut self,
        home: &Path,
        root: &Project,
        peer: &Path,
        now: u64,
        read: impl FnOnce(&Side<'_>, &Side<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let parent = root.root.parent().ok_or(WorktreeRequired)?;
        let other = Project::open(parent, peer).map_err(|_| WorktreeRequired)?;
        if root.workspace != self.workspace
            || root.root == other.root
            || !self.activity_permission().is_ok_and(|g| g.connections)
        {
            return Err(WorktreeRequired);
        }
        let a = binding(root).ok_or(WorktreeRequired)?;
        let b = binding(&other).ok_or(WorktreeRequired)?;
        if a.repository != b.repository || a.checkout == b.checkout {
            return Err(WorktreeRequired);
        }
        let mut previous = Store::existing(home, &other.workspace)?.ok_or(WorktreeRequired)?;
        let behavior = TransactionBehavior::Immediate;
        let (subject_tx, baseline_tx);
        if self.workspace.project_id < other.workspace.project_id {
            subject_tx = self.conn.transaction_with_behavior(behavior)?;
            baseline_tx = previous.conn.transaction_with_behavior(behavior)?;
        } else {
            baseline_tx = previous.conn.transaction_with_behavior(behavior)?;
            subject_tx = self.conn.transaction_with_behavior(behavior)?;
        }
        let subject = Side::open(&subject_tx, root, a, now)?;
        let baseline = Side::open(&baseline_tx, &other, b, now)?;
        let result = read(&subject, &baseline);
        if binding(root).as_ref() != Some(&subject.binding)
            || binding(&other).as_ref() != Some(&baseline.binding)
        {
            return Err(WorktreeRequired);
        }
        baseline_tx.commit()?;
        subject_tx.commit()?;
        result
    }

    pub fn worktree_baselines(
        &mut self,
        home: &Path,
        root: &Project,
        peer: &Path,
        subject: &SessionId,
        now: u64,
    ) -> Result<Vec<Candidate>, StoreError> {
        self.with_peer(home, root, peer, now, |current, previous| {
            current.verify(subject)?;
            reconstruct(&current.activity, subject)?.failure(None)?;
            Ok(previous
                .activity
                .sessions
                .iter()
                .filter(|s| {
                    s.status == Status::Completed
                        && s.failed_tools == 0
                        && s.errors == 0
                        && previous.eligible(s)
                })
                .map(|s| Candidate {
                    id: s.session.id.clone(),
                    runtime: s.session.runtime,
                    last_at: s.last_at,
                    gaps: s.gaps,
                })
                .collect())
        })
    }

    pub fn investigate_worktree(
        &mut self,
        home: &Path,
        root: &Project,
        peer: &Path,
        selection: &Selection,
        now: u64,
    ) -> Result<Investigation, StoreError> {
        let id = selection.baseline.as_ref().ok_or(StoreError::Ineligible)?;
        self.with_peer(home, root, peer, now, |current, previous| {
            let worktrees = Worktrees {
                subject: current.verify(&selection.subject)?,
                baseline: previous.verify(id)?,
                baseline_project: previous
                    .activity
                    .sessions
                    .iter()
                    .find(|s| s.session.id == *id)
                    .ok_or(WorktreeRequired)?
                    .session
                    .workspace
                    .project_id
                    .clone(),
            };
            let mut subject = reconstruct(&current.activity, &selection.subject)?;
            let lead = subject.failure(selection.focus.as_ref())?;
            let mut baseline = reconstruct(&previous.activity, id)?;
            let alignment = baseline.align(subject.focus())?;
            let before = previous.snapshot(baseline.focus().snapshot_id)?;
            let after = current.snapshot(subject.focus().snapshot_id)?;
            let comparison = match (before, after) {
                (Some(a), Some(b)) => Some(compare(&a, &b)?),
                _ => None,
            };
            let mut report = Investigation {
                version: 1,
                workspace: root.workspace.clone(),
                worktrees: Some(worktrees),
                observed_at: now,
                subject,
                lead,
                baseline: Some(baseline),
                alignment: Some(alignment),
                comparison,
                summary: String::new(),
            };
            report.summary = summary::render(&report);
            Ok(report)
        })
    }
}
