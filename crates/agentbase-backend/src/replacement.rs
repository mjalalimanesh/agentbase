//! Linux replacement for existing settings files. Keep a handle to the parent
//! across staging, verification and exchange, and never follow a leaf link.
use crate::edits::EditError;
use crate::local::open_directory;
use crate::settings::MAX_SETTINGS;
use rustix::fs::{AtFlags, Mode, OFlags, RenameFlags, openat, renameat_with, unlinkat};
use rustix::process::geteuid;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
struct Identity {
    device: u64,
    inode: u64,
    mode: u32,
}

impl Identity {
    fn read(file: &File) -> Result<Self, EditError> {
        let m = file.metadata()?;
        if !m.is_file() || m.nlink() != 1 || m.uid() != geteuid().as_raw() || m.mode() & 0o7113 != 0
        {
            return Err(EditError::UnsafePath);
        }
        Ok(Self {
            device: m.dev(),
            inode: m.ino(),
            mode: m.mode() & 0o777,
        })
    }
}

#[derive(PartialEq, Eq)]
struct Contents {
    identity: Identity,
    body: String,
}

fn read_at(dir: &File, name: &str) -> Result<Contents, EditError> {
    let file = File::from(
        openat(
            dir,
            name,
            OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::RDONLY,
            Mode::empty(),
        )
        .map_err(|_| EditError::UnsafePath)?,
    );
    let identity = Identity::read(&file)?;
    let mut body = String::new();
    file.take(MAX_SETTINGS + 1).read_to_string(&mut body)?;
    if body.len() as u64 > MAX_SETTINGS {
        return Err(EditError::Unsupported);
    }
    Ok(Contents { identity, body })
}

pub struct Target {
    parent_path: PathBuf,
    parent: File,
    name: String,
    original: Contents,
}

impl Target {
    pub fn open(path: &Path) -> Result<Self, EditError> {
        let parent_path = path.parent().ok_or(EditError::UnsafePath)?.to_owned();
        let parent = open_directory(&parent_path).map_err(|_| EditError::UnsafePath)?;
        let meta = parent.metadata()?;
        if meta.uid() != geteuid().as_raw() || meta.mode() & 0o002 != 0 {
            return Err(EditError::UnsafePath);
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(EditError::UnsafePath)?
            .to_owned();
        let original = read_at(&parent, &name)?;
        if original.identity.mode & 0o200 == 0 {
            return Err(EditError::UnsafePath);
        }
        Ok(Self {
            parent_path,
            parent,
            name,
            original,
        })
    }

    pub fn lock(&self) -> Result<(), EditError> {
        self.parent.try_lock().map_err(|_| EditError::Conflict)?;
        self.recheck()
    }

    pub fn body(&self) -> &str {
        &self.original.body
    }

    pub fn identity(&self) -> String {
        let id = &self.original.identity;
        format!("{}:{}:{}", id.device, id.inode, id.mode)
    }

    pub(crate) fn directory_id(&self) -> Result<(u64, u64), EditError> {
        let metadata = self.parent.metadata()?;
        Ok((metadata.dev(), metadata.ino()))
    }

    pub(crate) fn same_parent(&self) -> bool {
        let Ok(expected) = self.parent.metadata() else {
            return false;
        };
        open_directory(&self.parent_path)
            .and_then(|f| f.metadata())
            .is_ok_and(|now| now.dev() == expected.dev() && now.ino() == expected.ino())
    }

    pub(crate) fn recheck(&self) -> Result<(), EditError> {
        if !self.same_parent()
            || !read_at(&self.parent, &self.name).is_ok_and(|now| now == self.original)
        {
            return Err(EditError::Conflict);
        }
        Ok(())
    }

    /// A protected recovery copy must already have been synced before this call.
    pub fn install(&self, proposed: &str) -> Result<(), EditError> {
        self.install_with(proposed, || Ok(()), || {})
    }

    /// A private owner file may need tighter permissions than the input.
    pub(crate) fn install_private(&self, proposed: &str) -> Result<(), EditError> {
        self.install_mode(proposed, 0o600, || Ok(()), || {})
    }

    fn install_with(
        &self,
        proposed: &str,
        after_stage: impl FnOnce() -> Result<(), EditError>,
        before_swap: impl FnOnce(),
    ) -> Result<(), EditError> {
        self.install_mode(
            proposed,
            self.original.identity.mode,
            after_stage,
            before_swap,
        )
    }

    fn install_mode(
        &self,
        proposed: &str,
        mode: u32,
        after_stage: impl FnOnce() -> Result<(), EditError>,
        before_swap: impl FnOnce(),
    ) -> Result<(), EditError> {
        let dir = &self.parent;
        let temp = format!(".agentbase-{}.tmp", super::edits::random_id()?);
        let mut staged = File::from(
            openat(
                dir,
                temp.as_str(),
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::from_bits_truncate(0o600),
            )
            .map_err(|_| EditError::Io)?,
        );
        let exchange = || {
            renameat_with(
                dir,
                temp.as_str(),
                dir,
                self.name.as_str(),
                RenameFlags::EXCHANGE,
            )
        };
        let mut exchanged = false;
        let result = (|| {
            staged.write_all(proposed.as_bytes())?;
            staged.set_permissions(std::fs::Permissions::from_mode(mode))?;
            staged.sync_all()?;
            let staged_id = Identity::read(&staged)?;
            after_stage()?;
            self.recheck()?;
            let matches_staged = |name: &str| {
                read_at(dir, name)
                    .is_ok_and(|now| now.identity == staged_id && now.body == proposed)
            };
            if !matches_staged(&temp) {
                return Err(EditError::Conflict);
            }
            before_swap();
            // Atomic exchange keeps a late editor's inode available for inspection.
            exchange().map_err(|_| EditError::Conflict)?;
            exchanged = true;
            if !matches_staged(&self.name) {
                // Another writer touched the destination. Preserve both files.
                return Err(EditError::RecoveryNeeded);
            }
            if !read_at(dir, &temp).is_ok_and(|now| now == self.original) || !self.same_parent() {
                if !matches_staged(&self.name) || exchange().is_err() {
                    return Err(EditError::RecoveryNeeded);
                }
                exchanged = false;
                return Err(EditError::Conflict);
            }
            dir.sync_all().map_err(|_| EditError::RecoveryNeeded)?;
            Ok(())
        })();
        if exchanged && result.is_err() {
            return result;
        }
        let remove = if exchanged {
            read_at(dir, &temp).is_ok_and(|now| now == self.original)
        } else {
            let ours = Identity::read(&staged)?;
            read_at(dir, &temp).is_ok_and(|now| now.identity == ours)
        };
        if !remove {
            return Err(EditError::RecoveryNeeded);
        }
        unlinkat(dir, temp.as_str(), AtFlags::empty()).map_err(|_| EditError::RecoveryNeeded)?;
        dir.sync_all().map_err(|_| EditError::RecoveryNeeded)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn interrupted_stage_does_not_touch_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "before").unwrap();
        let target = Target::open(&path).unwrap();
        target.lock().unwrap();
        let result = target.install_with("after", || Err(EditError::Io), || {});
        assert!(matches!(result, Err(EditError::Io)));
        assert_eq!(fs::read_to_string(path).unwrap(), "before");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn preserve_an_unrelated_file_at_the_staging_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "before").unwrap();
        let target = Target::open(&path).unwrap();
        target.lock().unwrap();
        let result = target.install_with(
            "after",
            || {
                let name = fs::read_dir(dir.path())
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .find(|path| path.extension().is_some_and(|ext| ext == "tmp"))
                    .unwrap();
                fs::rename(&name, dir.path().join("moved")).unwrap();
                fs::write(name, "foreign").unwrap();
                Ok(())
            },
            || {},
        );
        assert!(matches!(result, Err(EditError::RecoveryNeeded)));
        assert_eq!(fs::read_to_string(path).unwrap(), "before");
        assert!(
            fs::read_dir(dir.path())
                .unwrap()
                .any(|e| fs::read_to_string(e.unwrap().path()).unwrap() == "foreign")
        );
    }

    #[test]
    fn detect_race_after_last_check_and_reinstate_late_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, "before").unwrap();
        let target = Target::open(&path).unwrap();
        target.lock().unwrap();
        let result =
            target.install_with("after", || Ok(()), || fs::write(&path, "external").unwrap());
        assert!(matches!(result, Err(EditError::Conflict)));
        assert_eq!(fs::read_to_string(path).unwrap(), "external");
    }

    #[test]
    fn reject_another_writer_and_replaced_parent() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("config");
        fs::create_dir(&parent).unwrap();
        let path = parent.join("settings.json");
        fs::write(&path, "before").unwrap();
        let target = Target::open(&path).unwrap();
        target.lock().unwrap();
        assert!(matches!(
            Target::open(&path).unwrap().lock(),
            Err(EditError::Conflict)
        ));
        let moved = dir.path().join("moved");
        fs::rename(&parent, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &parent).unwrap();
        assert!(matches!(target.install("after"), Err(EditError::Conflict)));
        assert_eq!(fs::read_to_string(path).unwrap(), "before");
    }
}
