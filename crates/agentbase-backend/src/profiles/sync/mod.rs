//! A dry run resolves the desired state against this workspace. Every change
//! requires an explicit choice, then a preview bound to the current evidence.
mod resolve;
mod tracking;

use super::{
    Error, catalog,
    library::{self, Version},
    manifest::{self, Spec},
};
use crate::{
    edits::batch,
    local::Project,
    model::{DigestId, ResourceId, RevisionId},
    registry::Runtime,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::Path;
pub use tracking::{Assignment, Run, assignment, detach, runs};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, tag = "mode")]
pub enum Decision {
    Keep {},
    Skip {},
    Replace {},
    Map {
        reference: ResourceId,
        revision: DigestId,
    },
    Override {
        spec: Spec,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choice {
    pub slot: String,
    pub target: Runtime,
    pub decision: Decision,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub version: Version,
    pub targets: Vec<Runtime>,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Matched,
    Add,
    Change,
    Remove,
    Missing,
    Conflict,
    Unsupported,
    Mapped,
    Kept,
    Skipped,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Note {
    UnsupportedAgent,
    MissingSource,
    UnknownValue,
    LowerPriority,
    MissingBinding,
    MultipleMatches,
    ExecutableReview,
    DifferentPin,
    MappingChanged,
    MissingDependency,
    UnverifiedDependency,
    ApprovalChange,
    AccessExpansion,
    SharedFile,
    Unset,
    Override,
    HookSwitch,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub target: Runtime,
    pub slot: String,
    pub state: State,
    pub blocked: bool,
    pub path: Option<String>,
    pub desired: String,
    pub actual: Option<String>,
    pub notes: Vec<Note>,
    pub consumers: Vec<Runtime>,
    pub dependencies: Vec<String>,
    pub reference: Option<ResourceId>,
    pub selected: bool,
    #[serde(skip)]
    change: Option<batch::Change>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub token: RevisionId,
    pub selection: Selection,
    pub rows: Vec<Row>,
    pub changes: Option<batch::Preview>,
    pub blocked: usize,
    pub gaps: usize,
    pub assigned: bool,
    #[serde(skip)]
    request: batch::Request,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultRecord {
    pub assignment: Option<Assignment>,
    pub files: Option<batch::Report>,
}

pub fn preview(
    db: &Connection,
    home: &Path,
    project: &Project,
    selection: &Selection,
) -> Result<Plan, Error> {
    let manifest = library::read(db, &selection.version)?;
    let previous = assignment(db, project, &selection.version.profile)?;
    let mut selection = selection.clone();
    if selection.targets.is_empty()
        || selection.targets.len() > 18
        || selection.choices.len() > manifest::MAX_ITEMS * 18
    {
        return Err(Error::Targets);
    }
    selection.targets.sort();
    selection
        .choices
        .sort_by(|a, b| (&a.slot, a.target).cmp(&(&b.slot, b.target)));
    if selection.targets.windows(2).any(|v| v[0] == v[1])
        || selection
            .choices
            .windows(2)
            .any(|v| v[0].slot == v[1].slot && v[0].target == v[1].target)
    {
        return Err(Error::Targets);
    }
    let catalog = catalog::scan(home, project)?;
    let rows = resolve::evaluate(&manifest, &catalog, &selection)?;
    let operations = rows
        .iter()
        .filter(|row| !row.blocked && row.selected)
        .filter_map(|r| r.change.clone())
        .collect::<Vec<_>>();
    let empty = operations.is_empty();
    let request = batch::Request::Update {
        changes: operations,
    };
    let changes = if empty {
        None
    } else {
        Some(batch::preview(home, project, &request)?)
    };
    let blocked = rows.iter().filter(|r| r.blocked).count();
    let binding = serde_json::to_vec(&(
        &selection,
        previous.as_ref().map(|a| &a.stamp),
        &rows,
        &changes,
        &catalog.claude.sources,
        &catalog.codex.sources,
        catalog.gaps,
    ))
    .map_err(|_| Error::Format)?;
    let token = project
        .workspace
        .resource("profile-sync/v1")
        .revision(&binding);
    let assigned = previous.is_some_and(|a| a.selection == selection);
    Ok(Plan {
        token,
        selection,
        rows,
        changes,
        blocked,
        gaps: catalog.gaps,
        assigned,
        request,
    })
}

pub fn check(
    db: &Connection,
    home: &Path,
    project: &Project,
    selection: &Selection,
    token: &RevisionId,
) -> Result<Run, Error> {
    let plan = preview(db, home, project, selection)?;
    if *token != plan.token {
        return Err(Error::Conflict);
    }
    tracking::check(db, project, plan)
}

pub fn assign(
    db: &Connection,
    home: &Path,
    project: &Project,
    selection: &Selection,
    token: &RevisionId,
    apply: bool,
) -> Result<ResultRecord, Error> {
    assign_with(
        db,
        home,
        project,
        selection,
        token,
        apply,
        |request, token| {
            batch::apply_profile(home, project, request, token, &selection.version.revision)
        },
    )
}

pub(crate) fn assign_with(
    db: &Connection,
    home: &Path,
    project: &Project,
    selection: &Selection,
    token: &RevisionId,
    apply: bool,
    install: impl FnOnce(&batch::Request, &RevisionId) -> Result<batch::Report, crate::edits::EditError>,
) -> Result<ResultRecord, Error> {
    let plan = preview(db, home, project, selection)?;
    if *token != plan.token {
        return Err(Error::Conflict);
    }
    if apply && plan.blocked != 0 {
        return Err(Error::Pending);
    }
    let version = &selection.version;
    let previous = assignment(db, project, &version.profile)?;
    if previous.is_none()
        && db.query_row(
            "SELECT COUNT(*) FROM assignments WHERE profile=?1",
            [version.profile.as_str()],
            |r| r.get::<_, i64>(0),
        )? >= 200
    {
        return Err(Error::Full);
    }
    let files = if apply
        && let Some(preview) = &plan.changes
        && !preview.files.is_empty()
    {
        Some(install(&plan.request, &preview.token)?)
    } else {
        None
    };
    if plan.assigned && files.is_none() {
        return Ok(ResultRecord {
            assignment: previous,
            files,
        });
    }
    let assignment = tracking::record(db, project, previous, plan, files.as_ref())
        .map_err(|e| if files.is_some() { Error::Recovery } else { e })?;
    Ok(ResultRecord { assignment, files })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revert {
    pub token: RevisionId,
    pub prior: Option<Selection>,
    pub changes: Option<batch::Preview>,
    #[serde(skip)]
    request: Option<batch::Request>,
}

pub fn revert(
    db: &Connection,
    home: &Path,
    project: &Project,
    profile: &DigestId,
) -> Result<Revert, Error> {
    let current = assignment(db, project, profile)?.ok_or(Error::Missing)?;
    let rollback = current.rollback.ok_or(Error::NoChange)?;
    let request = rollback.set.map(|id| batch::Request::Restore { id });
    let changes = request
        .as_ref()
        .map(|req| batch::preview(home, project, req))
        .transpose()?;
    let body = serde_json::to_vec(&(&current.stamp, &rollback.prior, &changes))
        .map_err(|_| Error::Format)?;
    let token = project
        .workspace
        .resource("profile-revert/v1")
        .revision(&body);
    Ok(Revert {
        token,
        prior: rollback.prior,
        changes,
        request,
    })
}

pub fn undo(
    db: &Connection,
    home: &Path,
    project: &Project,
    profile: &DigestId,
    token: &RevisionId,
) -> Result<ResultRecord, Error> {
    let plan = revert(db, home, project, profile)?;
    if *token != plan.token {
        return Err(Error::Conflict);
    }
    let current = assignment(db, project, profile)?.ok_or(Error::Missing)?;
    let files = if let (Some(request), Some(preview)) = (&plan.request, &plan.changes)
        && !preview.files.is_empty()
    {
        Some(batch::apply_profile(
            home,
            project,
            request,
            &preview.token,
            &current.selection.version.revision,
        )?)
    } else {
        None
    };
    let assignment = tracking::revert(db, project, current, plan.prior, files.as_ref())
        .map_err(|e| if files.is_some() { Error::Recovery } else { e })?;
    Ok(ResultRecord { assignment, files })
}
