use super::{
    Error,
    manifest::{Difference, Manifest, Origin},
    sync,
};
use crate::{
    edits::random_id,
    local::{Project, now_ms},
    model::{DigestId, RevisionId},
    storage::{self, StoreError},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub fn open(home: &Path, create: bool) -> Result<Connection, Error> {
    let exists = home
        .join(".skillhub/agentbase/profiles.sqlite3")
        .try_exists()
        .map_err(|_| StoreError::UnsafePath)?;
    let mut db = if !create && !exists {
        Connection::open_in_memory()?
    } else {
        let root = storage::private_dir(home, &[".skillhub", "agentbase"])?;
        storage::private_database(&root.join("profiles.sqlite3"))?
    };
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version == 0 && (create || !exists) {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
            tx.execute_batch(include_str!("001.sql"))?;
        }
        tx.commit()?;
    } else if version != 1 {
        return Err(StoreError::Schema.into());
    }
    if !create {
        db.execute_batch("PRAGMA query_only=ON;")?;
    }
    Ok(db)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Version {
    pub profile: DigestId,
    pub revision: DigestId,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Draft {
    pub base: Option<Version>,
    pub document: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub token: RevisionId,
    pub revision: DigestId,
    pub document: String,
    pub manifest: Manifest,
    pub differences: Vec<Difference>,
    pub previous_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub version: Version,
    pub name: String,
    pub number: i64,
    pub saved_at: u64,
    pub origin: Option<Origin>,
    pub items: usize,
    pub assigned: Option<DigestId>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub version: Version,
    pub number: i64,
    pub saved_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    pub name: String,
    pub origin: Option<Origin>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub compared: Option<Compared>,
    pub version: Version,
    pub manifest: Manifest,
    pub document: String,
    pub history: Vec<Saved>,
    pub comparison: Option<Vec<Difference>>,
    pub assignment: Option<sync::Assignment>,
    pub runs: Vec<sync::Run>,
}

fn parse(s: String) -> Result<DigestId, Error> {
    DigestId::try_from(s).map_err(|_| StoreError::Schema.into())
}

pub fn read(db: &Connection, version: &Version) -> Result<Manifest, Error> {
    let text: String = db
        .query_row(
            "SELECT document FROM versions WHERE profile=?1 AND revision=?2",
            params![version.profile.as_str(), version.revision.as_str()],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(Error::Missing)?;
    let manifest = Manifest::parse(&text)?;
    if manifest.revision()? != version.revision {
        return Err(StoreError::Schema.into());
    }
    Ok(manifest)
}

fn history(db: &Connection, profile: &DigestId) -> Result<Vec<Saved>, Error> {
    let mut stmt = db.prepare(
        "SELECT revision,number,saved_at FROM versions WHERE profile=?1 ORDER BY number DESC",
    )?;
    let mut rows = stmt.query([profile.as_str()])?;
    let mut history = Vec::new();
    while let Some(row) = rows.next()? {
        history.push(Saved {
            version: Version {
                profile: profile.clone(),
                revision: parse(row.get(0)?)?,
            },
            number: row.get(1)?,
            saved_at: row.get(2)?,
        });
    }
    Ok(history)
}

pub fn list(db: &Connection, project: &Project) -> Result<Vec<Summary>, Error> {
    let workspace = project.workspace.resource("assignment/v1");
    let mut stmt = db.prepare(
        "SELECT v.profile,v.revision,v.number,v.saved_at,a.revision FROM versions v
        LEFT JOIN assignments a ON v.profile=a.profile AND a.workspace=?1
        WHERE v.number=(SELECT MAX(number) FROM versions WHERE profile=v.profile)
        ORDER BY v.saved_at DESC,v.profile",
    )?;
    let mut rows = stmt.query([workspace.as_str()])?;
    let mut list = vec![];
    while let Some(row) = rows.next()? {
        let version = Version {
            profile: parse(row.get(0)?)?,
            revision: parse(row.get(1)?)?,
        };
        let m = read(db, &version)?;
        list.push(Summary {
            version,
            name: m.name,
            origin: m.origin,
            items: m.items.len(),
            number: row.get(2)?,
            saved_at: row.get(3)?,
            assigned: row.get::<_, Option<String>>(4)?.map(parse).transpose()?,
        });
    }
    Ok(list)
}

pub fn show(
    db: &Connection,
    project: &Project,
    version: &Version,
    compare: Option<DigestId>,
) -> Result<Detail, Error> {
    let m = read(db, version)?;
    let prior = compare
        .map(|revision| {
            read(
                db,
                &Version {
                    profile: version.profile.clone(),
                    revision,
                },
            )
        })
        .transpose()?;
    let comparison = prior.as_ref().map(|prior| m.compare(Some(prior)));
    Ok(Detail {
        compared: prior.map(|prior| Compared {
            name: prior.name,
            origin: prior.origin,
        }),
        version: version.clone(),
        document: m.document()?,
        manifest: m,
        history: history(db, &version.profile)?,
        comparison,
        assignment: sync::assignment(db, project, &version.profile)?,
        runs: sync::runs(db, project, &version.profile)?,
    })
}

fn latest(db: &Connection, version: &Version) -> Result<i64, Error> {
    let rows = history(db, &version.profile)?;
    let head = rows.first().ok_or(Error::Missing)?;
    if head.version != *version {
        return Err(Error::Conflict);
    }
    Ok(head.number)
}

pub fn review(db: &Connection, project: &Project, draft: &Draft) -> Result<Review, Error> {
    let manifest = Manifest::parse(&draft.document)?;
    let revision = manifest.revision()?;
    let prior = if let Some(base) = &draft.base {
        latest(db, base)?;
        if revision == base.revision {
            return Err(Error::NoChange);
        }
        Some(read(db, base)?)
    } else {
        None
    };
    manifest.check_origin(prior.as_ref())?;
    let token = project
        .workspace
        .resource("profile-review/v1")
        .revision(&serde_json::to_vec(&(&draft.base, &revision)).map_err(|_| Error::Format)?);
    Ok(Review {
        token,
        revision,
        document: manifest.document()?,
        differences: manifest.compare(prior.as_ref()),
        manifest,
        previous_name: prior.map(|p| p.name),
    })
}

pub fn save(
    db: &Connection,
    project: &Project,
    draft: &Draft,
    token: &RevisionId,
) -> Result<Saved, Error> {
    let plan = review(db, project, draft)?;
    if plan.token != *token {
        return Err(Error::Conflict);
    }
    let (profile, number) = match &draft.base {
        Some(v) => (v.profile.clone(), latest(db, v)? + 1),
        None => {
            if db.query_row("SELECT COUNT(DISTINCT profile) FROM versions", [], |r| {
                r.get::<_, i64>(0)
            })? >= 64
            {
                return Err(Error::Full);
            }
            (
                DigestId::derive(&[b"profile-id", random_id()?.as_bytes()]),
                1,
            )
        }
    };
    if number > 64 {
        return Err(Error::Full);
    }
    let saved_at = now_ms()?;
    let affected=db.execute("INSERT OR IGNORE INTO versions(profile,revision,number,saved_at,document) VALUES (?1,?2,?3,?4,?5)",
        params![profile.as_str(),plan.revision.as_str(),number,saved_at,plan.document])?;
    if affected == 0 {
        return Err(Error::Conflict);
    }
    Ok(Saved {
        version: Version {
            profile,
            revision: plan.revision,
        },
        number,
        saved_at,
    })
}

pub fn delete(db: &Connection, version: &Version) -> Result<(), Error> {
    latest(db, version)?;
    let id = version.profile.as_str();
    if db.query_row(
        "SELECT COUNT(*) FROM assignments WHERE profile=?1",
        [id],
        |r| r.get::<_, i64>(0),
    )? > 0
    {
        return Err(Error::InUse);
    }
    db.execute("DELETE FROM versions WHERE profile=?1", [id])?;
    Ok(())
}
