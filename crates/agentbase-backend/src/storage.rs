//! Workspace-local, private SQLite storage. Every connection checks the schema
//! before use. Errors crossing the transport boundary never include SQL or paths.
use crate::model::Workspace;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Private storage is unavailable on this platform")]
    Unsupported,
    #[error("Private storage path is unavailable or not protected")]
    UnsafePath,
    #[error("Local database unavailable")]
    Database(#[from] rusqlite::Error),
    #[error("Unsupported storage version")]
    Schema,
    #[error("Stored record is invalid")]
    Invalid(#[from] serde_json::Error),
    #[error("Record not found in this workspace")]
    Missing,
    #[error("Workspace mismatch")]
    WrongWorkspace,
    #[error(
        "Choose distinct linked worktrees with valid checkout evidence and additional context enabled in both projects"
    )]
    WorktreeRequired,
    #[error(
        "Choose a retained failure and a distinct completed baseline without failed tools or conflicting evidence"
    )]
    Ineligible,
    #[error("Choose a quiet period with distinct start and end times in UTC")]
    InvalidPreferences,
    #[error("Timed exceptions are available only for security findings")]
    InvalidException,
    #[error("The reviewed state has changed. Refresh and review again")]
    Conflict,
    #[error("Local storage limit reached")]
    Limit,
    #[error("Activity collection is off or permission has changed")]
    ConsentRequired,
}

#[cfg(unix)]
pub fn private_dir(home: &Path, parts: &[&str]) -> Result<PathBuf, StoreError> {
    use rustix::process::geteuid;
    use std::io::ErrorKind;
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, MetadataExt},
    };

    let mut dir = fs::canonicalize(home).map_err(|_| StoreError::UnsafePath)?;
    if !home.is_absolute() || !dir.is_dir() {
        return Err(StoreError::UnsafePath);
    }
    for &part in parts {
        if !matches!(
            Path::new(part).components().collect::<Vec<_>>().as_slice(),
            [std::path::Component::Normal(_)]
        ) {
            return Err(StoreError::UnsafePath);
        }
        dir.push(part);
        if let Err(error) = fs::DirBuilder::new().mode(0o700).create(&dir)
            && error.kind() != ErrorKind::AlreadyExists
        {
            return Err(StoreError::UnsafePath);
        }
        let metadata = fs::symlink_metadata(&dir).map_err(|_| StoreError::UnsafePath)?;
        // The existing .skillhub directory may be world-readable. Its children
        // must be private, and no directory may be writable by another user.
        let forbidden = if part == ".skillhub" { 0o022 } else { 0o077 };
        if !metadata.is_dir()
            || metadata.uid() != geteuid().as_raw()
            || metadata.mode() & forbidden != 0
        {
            return Err(StoreError::UnsafePath);
        }
    }
    Ok(dir)
}

#[cfg(not(unix))]
pub fn private_dir(_: &Path, _: &[&str]) -> Result<PathBuf, StoreError> {
    Err(StoreError::Unsupported)
}

#[cfg(unix)]
fn prepare_database(path: &Path) -> Result<(), StoreError> {
    use rustix::process::geteuid;
    use std::io::ErrorKind;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    if let Err(error) = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
        && error.kind() != ErrorKind::AlreadyExists
    {
        return Err(StoreError::UnsafePath);
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| StoreError::UnsafePath)?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.uid() != geteuid().as_raw()
        || metadata.mode() & 0o077 != 0
    {
        return Err(StoreError::UnsafePath);
    }
    Ok(())
}

#[cfg(not(unix))]
fn prepare_database(_: &Path) -> Result<(), StoreError> {
    Err(StoreError::Unsupported)
}

pub(crate) fn private_database(path: &Path) -> Result<Connection, StoreError> {
    prepare_database(path)?;
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    conn.busy_timeout(Duration::from_secs(2))?;
    conn.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;
                            PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY;",
    )?;
    Ok(conn)
}

pub struct Store {
    pub(crate) conn: Connection,
    pub(crate) workspace: Workspace,
}

impl Store {
    pub fn existing(home: &Path, workspace: &Workspace) -> Result<Option<Self>, StoreError> {
        let path = home
            .join(".skillhub/agentbase")
            .join(workspace.resource("storage/v1").as_str())
            .join("history.sqlite3");
        if !path.try_exists().map_err(|_| StoreError::UnsafePath)? {
            return Ok(None);
        }
        Self::open(home, workspace).map(Some)
    }
    pub fn open(home: &Path, workspace: &Workspace) -> Result<Self, StoreError> {
        let dir = private_dir(
            home,
            &[
                ".skillhub",
                "agentbase",
                workspace.resource("storage/v1").as_str(),
            ],
        )?;
        let path = dir.join("history.sqlite3");
        let mut conn = private_database(&path)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let migrations = [
            include_str!("schema/001.sql"),
            include_str!("schema/002.sql"),
            include_str!("schema/003.sql"),
            include_str!("schema/004.sql"),
            include_str!("schema/005.sql"),
            include_str!("schema/006.sql"),
            include_str!("schema/007.sql"),
            include_str!("schema/008.sql"),
            include_str!("schema/009.sql"),
        ];
        if !(0..=migrations.len() as i64).contains(&version) {
            return Err(StoreError::Schema);
        }
        for migration in &migrations[version as usize..] {
            tx.execute_batch(migration)?;
        }
        tx.commit()?;
        Ok(Self {
            conn,
            workspace: workspace.clone(),
        })
    }
}
