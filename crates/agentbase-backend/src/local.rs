//! Filesystem boundary for local scans. No user-supplied shell or Git commands.
use crate::model::Workspace;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LocalError {
    #[error("Project directory unavailable")]
    Missing,
    #[error("Project directory is outside the trusted scope")]
    Untrusted,
    #[error("System clock unavailable")]
    Clock,
}

pub fn now_ms() -> Result<u64, LocalError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| LocalError::Clock)?
        .as_millis()
        .try_into()
        .map_err(|_| LocalError::Clock)
}

pub struct Project {
    pub root: PathBuf,
    pub workspace: Workspace,
    pub codex_home: Option<PathBuf>,
}

impl Project {
    /// Discovery only accepts an immediate child of a configured parent.
    /// Recheck this at the filesystem boundary, including the final component.
    pub fn open(parent: &Path, project: &Path) -> Result<Self, LocalError> {
        if !parent.is_absolute() || project.parent() != Some(parent) {
            return Err(LocalError::Untrusted);
        }
        let parent = fs::canonicalize(parent).map_err(|_| LocalError::Missing)?;
        let metadata = fs::symlink_metadata(project).map_err(|_| LocalError::Missing)?;
        if !metadata.is_dir() || metadata.is_symlink() {
            return Err(LocalError::Untrusted);
        }
        let root = fs::canonicalize(project).map_err(|_| LocalError::Missing)?;
        if root.parent() != Some(&parent) {
            return Err(LocalError::Untrusted);
        }
        // A plain directory or unverified .git pointer provides no worktree ID.
        let git = root.join(".git");
        let worktree = (fs::symlink_metadata(&git).is_ok_and(|m| m.is_dir())
            && fs::symlink_metadata(git.join("HEAD")).is_ok_and(|m| m.is_file()))
        .then_some(root.as_path());
        let workspace = Workspace::new(&root, worktree);
        Ok(Self {
            root,
            workspace,
            codex_home: None,
        })
    }
}

/// Convert a normalized relative path to the slash-separated wire format.
/// Fail closed on ambiguous encodings rather than merging two lossy paths.
pub fn relative_name(path: &Path) -> Option<String> {
    let parts: Option<Vec<_>> = path
        .components()
        .map(|component| {
            let Component::Normal(part) = component else {
                return None;
            };
            part.to_str()
                .filter(|s| !s.contains(['/', '\\']) && !s.chars().any(char::is_control))
        })
        .collect();
    Some(parts?.join("/"))
}

#[cfg(unix)]
pub fn open_directory(path: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open, openat};
    if !path.is_absolute() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = open("/", flags, Mode::empty())?;
    for part in path.components() {
        match part {
            Component::RootDir => continue,
            Component::Normal(name) => dir = openat(dir, name, flags, Mode::empty())?,
            _ => return Err(io::ErrorKind::PermissionDenied.into()),
        }
    }
    Ok(dir.into())
}

#[cfg(unix)]
fn open_regular(path: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, openat};
    let parent = open_directory(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(openat(parent, name, flags, Mode::empty())?.into())
}

#[cfg(not(unix))]
fn open_regular(path: &Path) -> io::Result<File> {
    if fs::canonicalize(path)? != path {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    File::open(path)
}

pub fn read_small(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = open_regular(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}
