use super::{Error, Plan, Selection, Version};
use crate::{
    edits::{
        batch::{Outcome, Report},
        random_id,
    },
    local::{Project, now_ms},
    model::{DigestId, RevisionId},
    storage::StoreError,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Rollback {
    pub prior: Option<Selection>,
    pub set: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Assignment {
    pub stamp: RevisionId,
    pub saved_at: u64,
    pub selection: Selection,
    pub rollback: Option<Rollback>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Assigned,
    Applied,
    Failed,
    Reverted,
    Checked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Run {
    pub version: Version,
    pub recorded_at: u64,
    pub action: Action,
    pub differences: usize,
    pub blocked: usize,
    pub set: Option<String>,
}

pub fn assignment(
    db: &Connection,
    project: &Project,
    profile: &DigestId,
) -> Result<Option<Assignment>, Error> {
    let workspace = project.workspace.resource("assignment/v1");
    let row: Option<(String, String)> = db
        .query_row(
            "SELECT revision,assignment FROM assignments WHERE workspace=?1 AND profile=?2",
            params![workspace.as_str(), profile.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((revision, body)) = row else {
        return Ok(None);
    };
    let assignment: Assignment = serde_json::from_str(&body).map_err(StoreError::Invalid)?;
    let version = &assignment.selection.version;
    if version.profile != *profile
        || version.revision.as_str() != revision
        || assignment
            .rollback
            .as_ref()
            .and_then(|r| r.prior.as_ref())
            .is_some_and(|s| s.version.profile != *profile)
    {
        return Err(StoreError::Schema.into());
    }
    Ok(Some(assignment))
}

pub fn runs(db: &Connection, project: &Project, profile: &DigestId) -> Result<Vec<Run>, Error> {
    let workspace = project.workspace.resource("assignment/v1");
    let mut stmt=db.prepare("SELECT record FROM profile_runs WHERE workspace=?1 AND profile=?2 ORDER BY id DESC LIMIT 30")?;
    let mut rows = stmt.query(params![workspace.as_str(), profile.as_str()])?;
    let mut result = vec![];
    while let Some(row) = rows.next()? {
        let item = serde_json::from_str(&row.get::<_, String>(0)?).map_err(StoreError::Invalid)?;
        result.push(item);
    }
    Ok(result)
}

fn remember(db: &Connection, project: &Project, run: &Run) -> Result<(), Error> {
    let workspace = project.workspace.resource("assignment/v1");
    let item = &run.version;
    let data = serde_json::to_string(run).map_err(StoreError::Invalid)?;
    db.execute("INSERT INTO profile_runs(workspace,profile,revision,recorded_at,record) VALUES (?1,?2,?3,?4,?5)",
        params![workspace.as_str(),item.profile.as_str(),item.revision.as_str(),run.recorded_at,data])?;
    db.execute(
        "DELETE FROM profile_runs WHERE workspace=?1 AND profile=?2 AND id NOT IN
        (SELECT id FROM profile_runs WHERE workspace=?1 AND profile=?2 ORDER BY id DESC LIMIT 30)",
        params![workspace.as_str(), item.profile.as_str()],
    )?;
    Ok(())
}

fn save(
    db: &Connection,
    project: &Project,
    selection: Selection,
    rollback: Option<Rollback>,
) -> Result<Assignment, Error> {
    let workspace = project.workspace.resource("assignment/v1");
    let assignment = Assignment {
        stamp: workspace.revision(random_id()?.as_bytes()),
        saved_at: now_ms()?,
        selection,
        rollback,
    };
    let version = &assignment.selection.version;
    let data = serde_json::to_string(&assignment).map_err(StoreError::Invalid)?;
    db.execute("INSERT INTO assignments(workspace,profile,revision,assignment) VALUES (?1,?2,?3,?4)
        ON CONFLICT(workspace,profile) DO UPDATE SET revision=excluded.revision,assignment=excluded.assignment",
        params![workspace.as_str(),version.profile.as_str(),version.revision.as_str(),data])?;
    Ok(assignment)
}

pub fn detach(
    db: &Connection,
    project: &Project,
    profile: &DigestId,
    stamp: &RevisionId,
) -> Result<(), Error> {
    let current = assignment(db, project, profile)?.ok_or(Error::Missing)?;
    if current.stamp != *stamp {
        return Err(Error::Conflict);
    }
    let workspace = project.workspace.resource("assignment/v1");
    let keys = params![workspace.as_str(), profile.as_str()];
    db.execute(
        "DELETE FROM assignments WHERE workspace=?1 AND profile=?2",
        keys,
    )?;
    db.execute(
        "DELETE FROM profile_runs WHERE workspace=?1 AND profile=?2",
        keys,
    )?;
    Ok(())
}

fn differences(plan: &Plan) -> usize {
    plan.rows
        .iter()
        .filter(|r| r.change.is_some() || r.blocked || r.notes.contains(&super::Note::DifferentPin))
        .count()
}

// Recording a check is a separate explicit action. An ordinary preview
// never writes history and a check cannot consume a rollback or reassign.
pub(super) fn check(db: &Connection, project: &Project, plan: Plan) -> Result<Run, Error> {
    if !plan.assigned {
        return Err(Error::Conflict);
    }
    let run = Run {
        version: plan.selection.version.clone(),
        recorded_at: now_ms()?,
        action: Action::Checked,
        differences: differences(&plan),
        blocked: plan.blocked,
        set: None,
    };
    remember(db, project, &run)?;
    Ok(run)
}

pub(super) fn record(
    db: &Connection,
    project: &Project,
    previous: Option<Assignment>,
    plan: Plan,
    files: Option<&Report>,
) -> Result<Option<Assignment>, Error> {
    let set = files.map(|r| r.id.clone());
    let action = match files {
        Some(r) if r.outcome == Outcome::Applied => Action::Applied,
        Some(_) => Action::Failed,
        None => Action::Assigned,
    };
    remember(
        db,
        project,
        &Run {
            version: plan.selection.version.clone(),
            recorded_at: now_ms()?,
            action,
            differences: differences(&plan),
            blocked: plan.blocked,
            set: set.clone(),
        },
    )?;
    if action == Action::Failed {
        return Ok(previous);
    }
    let rollback = Rollback {
        prior: previous.map(|p| p.selection),
        set,
    };
    save(db, project, plan.selection, Some(rollback)).map(Some)
}

pub(super) fn revert(
    db: &Connection,
    project: &Project,
    current: Assignment,
    prior: Option<Selection>,
    files: Option<&Report>,
) -> Result<Option<Assignment>, Error> {
    let action = if files.is_none_or(|f| f.outcome == Outcome::Applied) {
        Action::Reverted
    } else {
        Action::Failed
    };
    let version = current.selection.version.clone();
    remember(
        db,
        project,
        &Run {
            version: version.clone(),
            recorded_at: now_ms()?,
            action,
            differences: files.map_or(0, |r| r.files.iter().map(|f| f.change.changes.len()).sum()),
            blocked: 0,
            set: files.map(|f| f.id.clone()),
        },
    )?;
    if action == Action::Failed {
        return Ok(Some(current));
    }
    if let Some(prior) = prior {
        save(db, project, prior, None).map(Some)
    } else {
        db.execute(
            "DELETE FROM assignments WHERE workspace=?1 AND profile=?2",
            params![
                project.workspace.resource("assignment/v1").as_str(),
                version.profile.as_str()
            ],
        )?;
        Ok(None)
    }
}
