//! Linux owner-controlled project directories. The same private file feeds
//! discovery and stream admission. Startup and preferences cannot write it.
use crate::{
    edits::{EditError, random_id},
    local::open_directory,
    model::RevisionId,
    replacement::Target,
    settings::MAX_SETTINGS,
};
use rustix::fs::{AtFlags, Mode, OFlags, RenameFlags, openat, renameat_with, unlinkat};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{ErrorKind, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
use thiserror::Error;

const NAME: &str = "agentbase-directories.json";
const LIMIT: usize = 64;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Check ownership, permissions and format of the local directory list")]
    Invalid,
    #[error(
        "Use distinct existing absolute directories or ~/ paths. Links and filesystem roots are unsupported"
    )]
    Path,
    #[error("Directory access changed. Reload the list and review again")]
    Conflict,
    #[error("No change to review")]
    Unchanged,
    #[error("Confirm the reviewed directories before making any changes")]
    Confirmation,
    #[error("Cannot confirm the directory update. Reload the list before retrying")]
    Storage,
}

impl Error {
    pub fn status(&self) -> u16 {
        match self {
            Self::Invalid | Self::Confirmation => 403,
            Self::Conflict | Self::Unchanged => 409,
            Self::Path => 422,
            Self::Storage => 503,
        }
    }
}

impl From<EditError> for Error {
    fn from(error: EditError) -> Self {
        match error {
            EditError::Conflict => Self::Conflict,
            EditError::UnsafePath | EditError::Unsupported => Self::Invalid,
            _ => Self::Storage,
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Grant {
    path: PathBuf,
    identity: String,
    tag: String,
}

#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    grants: Vec<Grant>,
    previous: Option<Vec<PathBuf>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub revision: RevisionId,
    pub roots: Vec<PathBuf>,
    pub unavailable: Vec<PathBuf>,
    pub can_restore: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "type", deny_unknown_fields)]
pub enum Change {
    Replace { roots: Vec<String> },
    Restore,
    Forget,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub review: RevisionId,
    pub added: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
    pub roots: Vec<PathBuf>,
    pub forget: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", deny_unknown_fields)]
pub enum Operation {
    List,
    Preview {
        revision: RevisionId,
        change: Change,
    },
    Apply {
        revision: RevisionId,
        change: Change,
        review: RevisionId,
        confirm: bool,
    },
}

fn identity(dir: &File) -> Result<String> {
    let meta = dir.metadata().map_err(|_| Error::Invalid)?;
    Ok(format!("{}:{}", meta.dev(), meta.ino()))
}

fn valid(path: &Path) -> bool {
    path.is_absolute()
        && path.parent().is_some()
        && path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
        && path
            .to_str()
            .is_some_and(|s| s.len() <= 4096 && !s.chars().any(char::is_control))
        && path.components().collect::<PathBuf>().as_os_str() == path.as_os_str()
}

fn checked(paths: &[PathBuf]) -> bool {
    paths.len() <= LIMIT
        && paths.iter().all(|p| valid(p))
        && paths.iter().collect::<BTreeSet<_>>().len() == paths.len()
}

fn normalize(home: &Path, roots: &[String]) -> Result<Vec<PathBuf>> {
    let paths: Vec<_> = roots
        .iter()
        .map(|raw| {
            let path = raw
                .strip_prefix("~/")
                .map_or_else(|| PathBuf::from(raw), |rest| home.join(rest));
            if raw.starts_with("~//") || raw.chars().any(char::is_control) {
                return Err(Error::Path);
            }
            Ok(path.components().collect::<PathBuf>())
        })
        .collect::<Result<_>>()?;
    if !checked(&paths) {
        return Err(Error::Path);
    }
    Ok(paths)
}

fn observed(path: &Path) -> Result<String> {
    identity(&open_directory(path).map_err(|_| Error::Path)?)
}

impl Grant {
    fn available(&self) -> bool {
        observed(&self.path).is_ok_and(|id| self.identity == id)
    }
}

impl Document {
    fn parse(raw: &str) -> Result<Self> {
        let doc: Self = serde_json::from_str(raw).map_err(|_| Error::Invalid)?;
        if doc.version != 1
            || !checked(&doc.paths())
            || doc.previous.as_ref().is_some_and(|p| !checked(p))
            || doc.grants.iter().any(|g| {
                g.tag.len() != 64
                    || !g
                        .tag
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    || !g.identity.split_once(':').is_some_and(|(dev, ino)| {
                        dev.parse::<u64>().is_ok() && ino.parse::<u64>().is_ok()
                    })
            })
        {
            return Err(Error::Invalid);
        }
        Ok(doc)
    }

    fn paths(&self) -> Vec<PathBuf> {
        self.grants.iter().map(|g| g.path.clone()).collect()
    }
}

struct Current {
    document: Document,
    revision: RevisionId,
    target: Option<Target>,
}

fn parent(home: &Path) -> Result<File> {
    let dir = open_directory(&home.join(".skillhub")).map_err(|_| Error::Invalid)?;
    let meta = dir.metadata().map_err(|_| Error::Invalid)?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o022 != 0 {
        return Err(Error::Invalid);
    }
    Ok(dir)
}

fn load(home: &Path, dir: &File) -> Result<Current> {
    let path = home.join(".skillhub").join(NAME);
    let scope = identity(dir)?;
    let target = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Ok(meta) if meta.is_file() && meta.mode() & 0o022 == 0 => {
            let file = Target::open(&path)?;
            let (dev, ino) = file.directory_id()?;
            if format!("{dev}:{ino}") != scope {
                return Err(Error::Conflict);
            }
            Some(file)
        }
        _ => return Err(Error::Invalid),
    };
    // An old installation could populate its array without confirmation.
    // Offer well-formed paths for review. Leave the original file untouched.
    let candidate = if target.is_none() {
        let prior =
            crate::local::read_small(&home.join(".skillhub/trusted-dirs.json"), MAX_SETTINGS)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
                .filter(|paths| !paths.is_empty() && checked(paths));
        serde_json::to_string(&Document {
            version: 1,
            grants: Vec::new(),
            previous: prior,
        })
        .map_err(|_| Error::Storage)?
    } else {
        String::new()
    };
    let raw = target.as_ref().map_or(candidate.as_str(), Target::body);
    let file_id = target.as_ref().map(Target::identity).unwrap_or_default();
    let document = Document::parse(raw)?;
    let revision = RevisionId::derive(&[
        b"directories/v1",
        scope.as_bytes(),
        file_id.as_bytes(),
        raw.as_bytes(),
    ]);
    Ok(Current {
        document,
        revision,
        target,
    })
}

pub fn list(home: &Path) -> Result<State> {
    let current = load(home, &parent(home)?)?;
    Ok(State {
        roots: current.document.paths(),
        unavailable: current
            .document
            .grants
            .iter()
            .filter(|g| !g.available())
            .map(|g| g.path.clone())
            .collect(),
        revision: current.revision,
        can_restore: current.document.previous.is_some(),
    })
}

/// Pin a running reader to this particular grant. Reauthorizing the directory
/// after revocation must not revive an old stream.
pub fn grant(home: &Path, path: &Path) -> Option<String> {
    let current = load(home, &parent(home).ok()?).ok()?;
    current
        .document
        .grants
        .into_iter()
        .find(|g| g.path == path && g.available())
        .map(|g| g.tag)
}

struct Prepared {
    display: Preview,
    body: String,
}

impl Current {
    fn prepare(&self, home: &Path, revision: &RevisionId, change: &Change) -> Result<Prepared> {
        if revision != &self.revision {
            return Err(Error::Conflict);
        }
        let old = self.document.paths();
        let forget = matches!(change, Change::Forget);
        let roots = match change {
            Change::Forget if self.document.previous.is_some() => old.clone(),
            Change::Forget => return Err(Error::Unchanged),
            Change::Replace { roots } => normalize(home, roots)?,
            Change::Restore => self.document.previous.clone().ok_or(Error::Unchanged)?,
        };
        if !forget && roots == old {
            return Err(Error::Unchanged);
        }
        let mut added = vec![];
        let mut grants = vec![];
        for path in &roots {
            if let Some(prior) = self.document.grants.iter().find(|g| g.path == *path) {
                grants.push(prior.clone());
                continue;
            }
            let id = observed(path)?;
            let tag = RevisionId::derive(&[
                b"grant/v1",
                revision.as_str().as_bytes(),
                path.as_os_str().as_encoded_bytes(),
                id.as_bytes(),
            ]);
            grants.push(Grant {
                path: path.clone(),
                identity: id,
                tag: tag.as_str().to_owned(),
            });
            added.push(path.clone());
        }
        let removed = old
            .iter()
            .filter(|path| !roots.contains(path))
            .cloned()
            .collect();
        let proposed = Document {
            version: 1,
            grants,
            previous: (!forget).then_some(old),
        };
        let body = serde_json::to_string_pretty(&proposed).map_err(|_| Error::Storage)?;
        if body.len() as u64 > MAX_SETTINGS {
            return Err(Error::Path);
        }
        let review = RevisionId::derive(&[
            b"directory-review/v1",
            revision.as_str().as_bytes(),
            body.as_bytes(),
        ]);
        Ok(Prepared {
            display: Preview {
                review,
                added,
                removed,
                roots,
                forget,
            },
            body,
        })
    }
}

pub fn preview(home: &Path, revision: &RevisionId, change: &Change) -> Result<Preview> {
    let current = load(home, &parent(home)?)?;
    Ok(current.prepare(home, revision, change)?.display)
}

fn first_save(home: &Path, dir: &File, body: &str) -> Result<()> {
    let temp = format!(".agentbase-{}.tmp", random_id()?);
    let mut file = File::from(
        openat(
            dir,
            temp.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_bits_truncate(0o600),
        )
        .map_err(|_| Error::Storage)?,
    );
    let mut stage = || -> Result<()> {
        file.write_all(body.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|_| Error::Storage)?;
        if identity(dir)? != identity(&parent(home)?)? {
            return Err(Error::Conflict);
        }
        renameat_with(dir, temp.as_str(), dir, NAME, RenameFlags::NOREPLACE)
            .map_err(|_| Error::Conflict)?;
        dir.sync_all().map_err(|_| Error::Storage)
    };
    let outcome = stage();
    if outcome.is_err() {
        let _ = unlinkat(dir, temp.as_str(), AtFlags::empty());
    }
    outcome
}

pub fn apply(
    home: &Path,
    revision: &RevisionId,
    change: &Change,
    review: &RevisionId,
    confirm: bool,
) -> Result<State> {
    if !confirm {
        return Err(Error::Confirmation);
    }
    let dir = parent(home)?;
    dir.try_lock().map_err(|_| Error::Conflict)?;
    let current = load(home, &dir)?;
    let prepared = current.prepare(home, revision, change)?;
    if prepared.display.review != *review {
        return Err(Error::Conflict);
    }
    // Current and previous lists are committed together. Recovery is always
    // another reviewed change and never grants access to the previous list.
    if let Some(target) = current.target {
        target.install_private(&prepared.body)?;
    } else {
        first_save(home, &dir, &prepared.body)?;
    }
    let updated = load(home, &dir)?;
    if updated.target.as_ref().map(Target::body) != Some(prepared.body.as_str()) {
        return Err(Error::Storage);
    }
    list(home)
}
