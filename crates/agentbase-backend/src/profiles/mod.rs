//! Local profile library. Portable manifests are declarative. Selections,
//! exceptions, observed drift and recovery references are private to a workspace.
pub mod catalog;
pub mod library;
pub mod manifest;
pub mod sync;

use crate::{
    edits::EditError,
    local::{LocalError, Project},
    model::{DigestId, RevisionId},
    storage::StoreError,
};
use library::{Draft, Version};
use rusqlite::TransactionBehavior;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error(
        "Use schema 1 JSON with only supported profile fields. Remove unknown keys, private data and duplicate fields"
    )]
    Format,
    #[error("Unsupported profile schema. Only version 1 can be imported")]
    Version,
    #[error("A profile can contain up to 48 entries and 64 KiB of JSON")]
    Size,
    #[error(
        "Use short labels without paths, secrets or punctuation. Entry IDs use lowercase letters, digits and hyphens"
    )]
    Name,
    #[error(
        "Check the collection name, next release number and exact previous revision. Origin changes require a separate review"
    )]
    Origin,
    #[error("Each entry ID and each target setting may appear only once")]
    Duplicate,
    #[error("Check for missing, repeated or circular dependencies")]
    Dependency,
    #[error("Choose distinct supported targets and one decision per entry and target")]
    Targets,
    #[error("This setting, mapping or target is unsupported")]
    Unsupported,
    #[error("The selected profile, assignment or files changed. Review the latest state")]
    Conflict,
    #[error("Resolve pending decisions and missing dependencies before applying")]
    Pending,
    #[error("No changes to save")]
    NoChange,
    #[error("Remove assignments in every project before deleting this profile")]
    InUse,
    #[error("The profile or revision was not found")]
    Missing,
    #[error(
        "The local library has reached its limit of 64 profiles, 64 versions per profile or 200 assignments per profile"
    )]
    Full,
    #[error("Private profile storage is unavailable or cannot be verified")]
    Database(#[from] rusqlite::Error),
    #[error("Files may have changed. Inspect change set recovery before retrying")]
    Recovery,
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Local(#[from] LocalError),
}

impl Error {
    pub fn status(&self) -> u16 {
        match self {
            Self::Missing => 404,
            Self::Conflict
            | Self::NoChange
            | Self::InUse
            | Self::Edit(EditError::Conflict | EditError::Diverged | EditError::NoChange) => 409,
            Self::Edit(EditError::UnsafePath) => 403,
            Self::Edit(EditError::Unsupported | EditError::Full | EditError::Script) => 422,
            Self::Edit(_)
            | Self::Database(_)
            | Self::Recovery
            | Self::Local(_)
            | Self::Store(_) => 503,
            _ => 422,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "action", deny_unknown_fields)]
pub enum Query {
    Index {},
    Review {
        draft: Draft,
    },
    Show {
        version: Version,
        compare: Option<DigestId>,
    },
    Preview {
        selection: sync::Selection,
    },
    Revert {
        profile: DigestId,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "action", deny_unknown_fields)]
pub enum Write {
    Save {
        draft: Draft,
        token: RevisionId,
    },
    Delete {
        version: Version,
    },
    Check {
        selection: sync::Selection,
        token: RevisionId,
    },
    Assign {
        selection: sync::Selection,
        token: RevisionId,
        apply: bool,
    },
    Undo {
        profile: DigestId,
        token: RevisionId,
    },
    Detach {
        profile: DigestId,
        stamp: RevisionId,
    },
}

pub fn query(home: &Path, project: &Project, request: Query) -> Result<Value, Error> {
    let conn = library::open(home, false)?;
    match request {
        Query::Index {} => Ok(json!({
            "profiles":library::list(&conn,project)?,
            "catalog":catalog::scan(home,project)?
        })),
        Query::Review { draft } => Ok(json!(library::review(&conn, project, &draft)?)),
        Query::Show { version, compare } => {
            Ok(json!(library::show(&conn, project, &version, compare)?))
        }
        Query::Preview { selection } => Ok(json!(sync::preview(&conn, home, project, &selection)?)),
        Query::Revert { profile } => Ok(json!(sync::revert(&conn, home, project, &profile)?)),
    }
}

pub fn write(home: &Path, project: &Project, request: Write) -> Result<Value, Error> {
    let mut conn = library::open(home, true)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let files = matches!(
        &request,
        Write::Assign { apply: true, .. } | Write::Undo { .. }
    );
    let result = match request {
        Write::Save { draft, token } => json!(library::save(&tx, project, &draft, &token)?),
        Write::Delete { version } => {
            library::delete(&tx, &version)?;
            json!({"deleted":true})
        }
        Write::Check { selection, token } => {
            json!(sync::check(&tx, home, project, &selection, &token)?)
        }
        Write::Assign {
            selection,
            token,
            apply,
        } => json!(sync::assign(&tx, home, project, &selection, &token, apply)?),
        Write::Undo { profile, token } => json!(sync::undo(&tx, home, project, &profile, &token)?),
        Write::Detach { profile, stamp } => {
            sync::detach(&tx, project, &profile, &stamp)?;
            json!({"detached":true})
        }
    };
    tx.commit().map_err(|e| {
        if files {
            Error::Recovery
        } else {
            Error::Database(e)
        }
    })?;
    Ok(result)
}
