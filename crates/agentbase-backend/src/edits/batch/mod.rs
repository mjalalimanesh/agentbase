//! Reviewed multi-file changes. The same replacement boundary serves single
//! edits, change sets and profile synchronization. No filesystem-wide atomicity
//! is assumed. A durable per-workspace record precedes the first exchange.
mod journal;
mod prepare;

use super::{Delta, EditError, Key, Layer, Target, lock_recovery, random_id};
use crate::{
    codex,
    local::{Project, now_ms},
    model::{DigestId, RevisionId},
};
use journal::{Journal, SavedFile};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    Shared,
    Local,
    Codex,
}

impl Destination {
    pub fn path(self) -> &'static str {
        match self {
            Self::Shared => Layer::Project.path(),
            Self::Local => Layer::Local.path(),
            Self::Codex => codex::PROJECT_PATH,
        }
    }
    pub fn layer(self) -> Layer {
        if self == Self::Local {
            Layer::Local
        } else {
            Layer::Project
        }
    }
    fn open(self, project: &Project) -> Result<Target, EditError> {
        Target::open(&project.root.join(self.path()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum Change {
    Set {
        layer: Layer,
        key: Key,
        value: bool,
    },
    Unset {
        layer: Layer,
        key: Key,
    },
    Codex {
        key: codex::Field,
        value: codex::Value,
    },
}

impl Change {
    pub fn destination(&self) -> Result<Destination, EditError> {
        match self {
            Change::Codex { .. } => Ok(Destination::Codex),
            Change::Set { layer, .. } | Change::Unset { layer, .. } => match layer {
                Layer::User => Err(EditError::UnsafePath),
                Layer::Project => Ok(Destination::Shared),
                Layer::Local => Ok(Destination::Local),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "action", deny_unknown_fields)]
pub enum Request {
    Update { changes: Vec<Change> },
    Restore { id: String },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub destination: Destination,
    pub before: RevisionId,
    pub after: RevisionId,
    pub changes: Vec<Delta>,
    pub selective: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Progress {
    Untouched,
    Installing,
    Installed,
    Restoring,
    Restored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Current {
    Prior,
    Applied,
    Changed,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Unfinished,
    Applied,
    RolledBack,
    Attention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Unchanged,
    AlreadyPrior,
    Untouched,
    Diverged,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub destination: Destination,
    pub reason: Reason,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub token: RevisionId,
    pub files: Vec<FileChange>,
    pub skipped: Vec<Skipped>,
    pub enabling: Vec<crate::hooks::Source>,
    pub inline_hooks: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReport {
    #[serde(flatten)]
    pub change: FileChange,
    pub progress: Progress,
    pub current: Current,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub id: String,
    pub created_at: u64,
    pub outcome: Outcome,
    pub reverts: Option<String>,
    pub profile: Option<DigestId>,
    pub files: Vec<FileReport>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub records: Vec<Report>,
    pub unreadable: usize,
}

struct Proposed {
    target: Target,
    change: FileChange,
    proposed: String,
}

struct Plan {
    preview: Preview,
    writes: Vec<Proposed>,
}

pub fn preview(home: &Path, project: &Project, request: &Request) -> Result<Preview, EditError> {
    Ok(prepare::plan(home, project, request)?.preview)
}

pub fn list(home: &Path, project: &Project) -> Result<History, EditError> {
    journal::list(home, project)
}

pub fn delete(home: &Path, project: &Project, id: &str) -> Result<(), EditError> {
    journal::delete(home, project, id)
}

// Keep the locks alive until all verification and recovery work is finished.
// A second independently opened handle for the same directory would contend
// with our own flock. Only lock the first handle for each unique parent.
fn lock(writes: &[Proposed]) -> Result<(), EditError> {
    let mut directories = BTreeSet::new();
    for proposed in writes {
        if directories.insert(proposed.target.directory_id()?) {
            proposed.target.lock()?;
        } else {
            proposed.target.recheck()?;
        }
    }
    Ok(())
}

pub fn apply(
    home: &Path,
    project: &Project,
    request: &Request,
    token: &RevisionId,
) -> Result<Report, EditError> {
    execute(home, project, request, token, None, |_, _| Ok(()))
}

pub(crate) fn apply_profile(
    home: &Path,
    project: &Project,
    request: &Request,
    token: &RevisionId,
    profile: &DigestId,
) -> Result<Report, EditError> {
    execute(
        home,
        project,
        request,
        token,
        Some(profile.clone()),
        |_, _| Ok(()),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    BeforeWrite,
    AfterWrite,
    BeforeRollback,
}

fn execute(
    home: &Path,
    project: &Project,
    request: &Request,
    token: &RevisionId,
    profile: Option<DigestId>,
    mut step: impl FnMut(Step, usize) -> Result<(), EditError>,
) -> Result<Report, EditError> {
    // Avoid even creating a recovery area on a stale confirmation.
    let plan = prepare::plan(home, project, request)?;
    if &plan.preview.token != token {
        return Err(EditError::Conflict);
    }
    if plan.writes.is_empty() {
        return Err(EditError::NoChange);
    }
    let dir = journal::directory(home, project, true)?.ok_or(EditError::Backup)?;
    let _lock = lock_recovery(&dir)?;
    lock(&plan.writes)?;
    let reverts = match request {
        Request::Restore { id } => Some(id.clone()),
        _ => None,
    };
    let limit = if reverts.is_none() { 16 } else { 20 };
    if journal::count(&dir)? >= limit {
        return Err(EditError::Full);
    }
    // Bind lower-priority layers and the source journal again under the writer lock.
    if prepare::plan(home, project, request)?.preview.token != *token {
        return Err(EditError::Conflict);
    }
    let mut journal = Journal {
        version: 1,
        id: random_id()?,
        created_at: now_ms().map_err(|_| EditError::Io)?,
        outcome: Outcome::Unfinished,
        reverts,
        profile,
        files: plan
            .writes
            .iter()
            .map(|p| SavedFile::new(project, p))
            .collect::<Result<_, _>>()?,
    };
    journal.save(&dir, true)?;
    journal::load(&dir, project, &journal.id)?;

    let result = (|| {
        for (index, proposed) in plan.writes.iter().enumerate() {
            step(Step::BeforeWrite, index)?;
            journal.files[index].progress = Progress::Installing;
            journal.save(&dir, false)?;
            proposed.target.install(&proposed.proposed)?;
            journal.files[index].progress = Progress::Installed;
            step(Step::AfterWrite, index)?;
            journal.save(&dir, false)?;
        }
        if journal
            .files
            .iter()
            .any(|f| f.current(project) != Current::Applied)
        {
            return Err(EditError::Conflict);
        }
        journal.outcome = Outcome::Applied;
        journal.save(&dir, false)
    })();
    if let Err(error) = result {
        journal.outcome = Outcome::Unfinished;
        let mut attention = matches!(error, EditError::RecoveryNeeded);
        for index in (0..journal.files.len()).rev() {
            let progress = journal.files[index].progress;
            if progress == Progress::Installing {
                if journal.files[index].current(project) == Current::Prior {
                    journal.files[index].progress = Progress::Untouched;
                } else {
                    attention = true;
                }
                continue;
            }
            if progress != Progress::Installed {
                continue;
            }
            let reverse = (|| {
                step(Step::BeforeRollback, index)?;
                let target = journal.files[index].change.destination.open(project)?;
                if !plan.writes[index].target.same_parent()
                    || target.body() != plan.writes[index].proposed
                {
                    return Err(EditError::Diverged);
                }
                journal.files[index].progress = Progress::Restoring;
                journal.save(&dir, false)?;
                target.install(&journal.files[index].original)?;
                journal.files[index].progress = Progress::Restored;
                journal.save(&dir, false)
            })();
            attention |= reverse.is_err();
        }
        journal.outcome = if attention {
            Outcome::Attention
        } else {
            Outcome::RolledBack
        };
        journal
            .save(&dir, false)
            .map_err(|_| EditError::RecoveryNeeded)?;
    }
    Ok(journal.report(project))
}

#[cfg(test)]
mod tests;
