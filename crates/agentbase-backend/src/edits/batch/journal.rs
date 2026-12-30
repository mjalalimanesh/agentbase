//! Private recovery contents are never serialized into a report or SQLite.
//! Each durable step replaces the entire journal, so interruption leaves a
//! previously synced version and at worst a private staging file.
use super::super::{RECOVERY_BYTES, reconcile};
use super::*;
use crate::{local::read_small, storage::private_dir};
use rustix::fs::{RenameFlags, renameat_with};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
};

const LIMIT: u64 = RECOVERY_BYTES * 3 + 65536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedFile {
    pub change: FileChange,
    pub progress: Progress,
    pub original: String,
    pub stamps: Vec<RevisionId>,
}

impl SavedFile {
    pub(super) fn new(project: &Project, p: &Proposed) -> Result<Self, EditError> {
        let resource = project.workspace.resource(p.change.destination.path());
        let stamps = p
            .change
            .changes
            .iter()
            .map(|d| reconcile::stamp(&p.proposed, d, &resource))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            change: p.change.clone(),
            progress: Progress::Untouched,
            original: p.target.body().to_owned(),
            stamps,
        })
    }
    pub(super) fn current(&self, project: &Project) -> Current {
        let Ok(target) = self.change.destination.open(project) else {
            return Current::Unavailable;
        };
        let revision = project
            .workspace
            .resource(self.change.destination.path())
            .revision(target.body().as_bytes());
        if self.change.before == revision {
            Current::Prior
        } else if self.change.after == revision {
            Current::Applied
        } else {
            Current::Changed
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal {
    pub version: u8,
    pub id: String,
    pub created_at: u64,
    pub reverts: Option<String>,
    pub profile: Option<DigestId>,
    pub outcome: Outcome,
    pub files: Vec<SavedFile>,
}

fn valid(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub(super) fn directory(
    home: &Path,
    project: &Project,
    create: bool,
) -> Result<Option<PathBuf>, EditError> {
    let key = project.workspace.resource("storage/v1");
    let parts = [".skillhub", "agentbase", key.as_str(), "changes"];
    if !create
        && !parts
            .iter()
            .fold(home.to_owned(), |path, part| path.join(part))
            .try_exists()?
    {
        return Ok(None);
    }
    Ok(Some(private_dir(home, &parts)?))
}

impl Journal {
    pub(super) fn save(&self, dir: &Path, create: bool) -> Result<(), EditError> {
        let bytes = serde_json::to_vec(self).map_err(|_| EditError::Backup)?;
        if bytes.len() as u64 > LIMIT {
            return Err(EditError::Backup);
        }
        let temp = format!(".{}.part", random_id()?);
        let dest = format!("{}.json", self.id);
        let handle = crate::local::open_directory(dir)?;
        let mut file = OpenOptions::new()
            .mode(0o600)
            .create_new(true)
            .write(true)
            .open(dir.join(&temp))
            .map_err(|_| EditError::Backup)?;
        let write = (|| -> std::io::Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            let flags = if create {
                RenameFlags::NOREPLACE
            } else {
                RenameFlags::empty()
            };
            renameat_with(&handle, temp.as_str(), &handle, dest.as_str(), flags)?;
            handle.sync_all()
        })();
        if write.is_err() {
            let _ = fs::remove_file(dir.join(&temp));
            return Err(EditError::Backup);
        }
        Ok(())
    }

    pub(super) fn report(&self, project: &Project) -> Report {
        Report {
            id: self.id.clone(),
            created_at: self.created_at,
            reverts: self.reverts.clone(),
            profile: self.profile.clone(),
            outcome: self.outcome,
            files: self
                .files
                .iter()
                .map(|f| FileReport {
                    change: f.change.clone(),
                    progress: f.progress,
                    current: f.current(project),
                })
                .collect(),
        }
    }
}

pub(super) fn load(dir: &Path, project: &Project, id: &str) -> Result<Journal, EditError> {
    if !valid(id) {
        return Err(EditError::Backup);
    }
    let path = dir.join(format!("{id}.json"));
    let meta = fs::symlink_metadata(&path).map_err(|_| EditError::Backup)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(EditError::Backup);
    }
    let data = read_small(&path, LIMIT).map_err(|_| EditError::Backup)?;
    let item: Journal = serde_json::from_slice(&data).map_err(|_| EditError::Backup)?;
    if item.version != 1
        || item.id != id
        || item.files.is_empty()
        || item.files.len() > 3
        || item.reverts.as_deref().is_some_and(|value| !valid(value))
    {
        return Err(EditError::Backup);
    }
    let mut seen = BTreeSet::new();
    for f in &item.files {
        let dest = f.change.destination;
        let resource = project.workspace.resource(dest.path());
        if !seen.insert(dest)
            || f.change.before != resource.revision(f.original.as_bytes())
            || f.stamps.len() != f.change.changes.len()
            || !(1..=4).contains(&f.stamps.len())
            || f.change
                .changes
                .iter()
                .any(|d| matches!(d, Delta::Hook { .. }) || d.path(dest.layer()) != dest.path())
        {
            return Err(EditError::Backup);
        }
    }
    Ok(item)
}

fn ids(dir: &Path) -> Result<Vec<String>, EditError> {
    let mut ids = Vec::new();
    for (index, entry) in fs::read_dir(dir)?.enumerate() {
        if index >= 256 {
            return Err(EditError::Full);
        }
        let name = entry?.file_name();
        if let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_suffix(".json"))
            .filter(|id| valid(id))
        {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}
pub(super) fn count(dir: &Path) -> Result<usize, EditError> {
    Ok(ids(dir)?.len())
}

pub(super) fn list(home: &Path, project: &Project) -> Result<History, EditError> {
    let mut history = History {
        records: vec![],
        unreadable: 0,
    };
    if let Some(dir) = directory(home, project, false)? {
        for id in ids(&dir)? {
            match load(&dir, project, &id) {
                Ok(item) => history.records.push(item.report(project)),
                Err(_) => history.unreadable += 1,
            }
        }
    }
    history.records.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(history)
}

pub(super) fn delete(home: &Path, project: &Project, id: &str) -> Result<(), EditError> {
    let dir = directory(home, project, false)?.ok_or(EditError::Backup)?;
    let lock: File = lock_recovery(&dir)?;
    load(&dir, project, id)?;
    fs::remove_file(dir.join(format!("{id}.json")))?;
    lock.sync_all()?;
    Ok(())
}
