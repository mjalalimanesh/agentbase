//! The only settings writer. Typed requests select fixed scopes, never paths.
//! Previews expose field-level deltas. Recovery copies remain local and private.
pub mod batch;
mod reconcile;
use crate::codex;
use crate::hooks::{self, Matcher, Script, Trigger};
use crate::json_file;
use crate::local::{Project, now_ms, read_small};
use crate::model::{ResourceId, RevisionId};
use crate::replacement::Target;
use crate::settings::{self, Key, Layer, MAX_SETTINGS, Status};
use crate::storage::{StoreError, private_dir};
use jsonc_parser::common::Ranged;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use thiserror::Error;

const RECOVERY_LIMIT: usize = 20;
const RECOVERY_BYTES: u64 = MAX_SETTINGS * 6 + 65536;

#[derive(Debug, Error)]
pub enum EditError {
    #[error("This file cannot be edited safely")]
    UnsafePath,
    #[error("Unsupported or ambiguous settings. No changes applied")]
    Unsupported,
    #[error(
        "Choose a readable project script with a matching interpreter. Use a relative path with no links or shell syntax"
    )]
    Script,
    #[error("Already configured. No changes needed")]
    NoChange,
    #[error("The file or preview changed. Review a fresh preview")]
    Conflict,
    #[error(
        "This setting or hook section also changed. Review the current source before editing it"
    )]
    Diverged,
    #[error("Could not prepare a protected recovery copy")]
    Backup,
    #[error("Recovery storage is full. Review and remove an old change set before proceeding")]
    Full,
    #[error("Could not prepare the requested change")]
    Io,
    #[error("Replacement could not be verified. Inspect the file and protected recovery copies")]
    RecoveryNeeded,
    #[error(transparent)]
    Storage(#[from] StoreError),
}

impl From<std::io::Error> for EditError {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}

pub(crate) fn random_id() -> Result<String, EditError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| EditError::Io)?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", tag = "operation", deny_unknown_fields)]
pub enum Edit {
    Codex {
        revision: RevisionId,
        key: codex::Field,
        value: codex::Value,
    },
    Set {
        layer: Layer,
        key: Key,
        value: bool,
    },
    Hook {
        layer: Layer,
        revision: RevisionId,
        change: hooks::edit::Mutation,
    },
    Reconcile {
        layer: Layer,
        backup: String,
    },
    Restore {
        layer: Layer,
        backup: String,
    },
}

impl Edit {
    fn layer(&self) -> Layer {
        match self {
            Edit::Codex { .. } => Layer::Project,
            Edit::Set { layer, .. }
            | Edit::Hook { layer, .. }
            | Edit::Restore { layer, .. }
            | Edit::Reconcile { layer, .. } => *layer,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Delta {
    Codex {
        key: codex::Field,
        before: codex::Value,
        after: codex::Value,
    },
    Hook {
        trigger: Trigger,
        matcher: Matcher,
        before: Option<Script>,
        after: Option<Script>,
    },
    Setting {
        key: Key,
        before: Option<bool>,
        after: Option<bool>,
    },
}

impl Delta {
    fn path(&self, layer: Layer) -> &'static str {
        if matches!(self, Self::Codex { .. }) {
            codex::PROJECT_PATH
        } else {
            layer.path()
        }
    }

    fn reverse(&self) -> Self {
        match self {
            Self::Codex { key, before, after } => Self::Codex {
                key: *key,
                before: *after,
                after: *before,
            },
            Self::Hook {
                trigger,
                matcher,
                before,
                after,
            } => Self::Hook {
                trigger: *trigger,
                matcher: *matcher,
                before: after.clone(),
                after: before.clone(),
            },
            Self::Setting { key, before, after } => Self::Setting {
                key: *key,
                before: *after,
                after: *before,
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub token: RevisionId,
    pub layer: Layer,
    pub path: &'static str,
    pub before: RevisionId,
    pub after: RevisionId,
    pub delta: Delta,
    pub restore: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub layer: Layer,
    pub created_at: u64,
    pub before: RevisionId,
    pub after: RevisionId,
    pub delta: Delta,
}

// No transport API returns this type, including the recovery list.
#[derive(Serialize, Deserialize)]
struct Backup {
    version: u32,
    info: BackupInfo,
    original: String,
    #[serde(default)]
    component_after: Option<RevisionId>,
}

struct Prepared {
    preview: Preview,
    proposed: String,
}

fn change_setting(original: &str, key: Key, value: bool) -> Result<(String, Delta), EditError> {
    let root = json_file::object(original).map_err(|_| EditError::Unsupported)?;
    let mut output = original.to_owned();
    let mut before = None;
    if let Some(prop) = root.get(key.spelling()) {
        let boolean = prop.value.as_boolean_lit().ok_or(EditError::Unsupported)?;
        if boolean.value == value {
            return Err(EditError::NoChange);
        }
        before = Some(boolean.value);
        output.replace_range(
            boolean.start()..boolean.end(),
            if value { "true" } else { "false" },
        );
    } else {
        let separator = if root.properties.is_empty() { "" } else { "," };
        let indent = if original.contains("\r\n") {
            "\r\n  "
        } else if original.contains('\n') {
            "\n  "
        } else {
            ""
        };
        output.insert_str(
            root.start() + 1,
            &format!(r#"{indent}"{}": {value}{separator}"#, key.spelling()),
        );
    }
    Ok((
        output,
        Delta::Setting {
            key,
            before,
            after: Some(value),
        },
    ))
}

fn recovery_dir(
    home: &Path,
    project: &Project,
    create: bool,
) -> Result<Option<PathBuf>, EditError> {
    let key = project.workspace.resource("storage/v1");
    let parts = [".skillhub", "agentbase", key.as_str(), "recovery"];
    if !create
        && !parts
            .iter()
            .fold(home.to_path_buf(), |dir, p| dir.join(p))
            .try_exists()?
    {
        return Ok(None);
    }
    Ok(Some(private_dir(home, &parts)?))
}

fn load_backup(dir: &Path, id: &str, project: &Project) -> Result<Backup, EditError> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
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
    let bytes = read_small(&path, RECOVERY_BYTES).map_err(|_| EditError::Backup)?;
    let backup: Backup = serde_json::from_slice(&bytes).map_err(|_| EditError::Backup)?;
    let info = &backup.info;
    let expected = project
        .workspace
        .resource(info.delta.path(info.layer))
        .revision(backup.original.as_bytes());
    if backup.version != 1 || info.id != id || expected != info.before || info.layer == Layer::User
    {
        return Err(EditError::Backup);
    }
    Ok(backup)
}

pub fn list(home: &Path, project: &Project) -> Result<Vec<BackupInfo>, EditError> {
    let Some(dir) = recovery_dir(home, project, false)? else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
            continue;
        };
        if let Ok(backup) = load_backup(&dir, id, project) {
            entries.push(backup.info);
        }
    }
    entries.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(entries)
}

fn lock_recovery(dir: &Path) -> Result<File, EditError> {
    let handle = crate::local::open_directory(dir)?;
    handle.try_lock().map_err(|_| EditError::Conflict)?;
    Ok(handle)
}

/// Delete exactly one reviewed recovery copy, independently of snapshot history.
pub fn delete(home: &Path, project: &Project, id: &str) -> Result<(), EditError> {
    let dir = recovery_dir(home, project, false)?.ok_or(EditError::Backup)?;
    let lock = lock_recovery(&dir)?;
    load_backup(&dir, id, project)?;
    fs::remove_file(dir.join(format!("{id}.json")))?;
    lock.sync_all()?;
    Ok(())
}

fn save_backup(
    dir: &Path,
    target: &Target,
    prepared: &Prepared,
    project: &Project,
) -> Result<BackupInfo, EditError> {
    let preview = &prepared.preview;
    let info = BackupInfo {
        id: random_id()?,
        created_at: now_ms().map_err(|_| EditError::Backup)?,
        layer: preview.layer,
        before: preview.before.clone(),
        after: preview.after.clone(),
        delta: preview.delta.clone(),
    };
    let bytes = serde_json::to_vec(&Backup {
        version: 1,
        info: info.clone(),
        original: target.body().to_owned(),
        component_after: Some(reconcile::stamp(
            &prepared.proposed,
            &info.delta,
            &project.workspace.resource(preview.path),
        )?),
    })
    .map_err(|_| EditError::Backup)?;
    if bytes.len() as u64 > RECOVERY_BYTES {
        return Err(EditError::Backup);
    }
    let path = dir.join(format!("{}.json", info.id));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| EditError::Backup)?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| EditError::Backup)?;
    File::open(dir)?.sync_all()?;
    Ok(info)
}

fn prepare(
    home: &Path,
    project: &Project,
    target: &Target,
    path: &'static str,
    edit: &Edit,
) -> Result<Prepared, EditError> {
    let layer = edit.layer();
    let resource: ResourceId = project.workspace.resource(path);
    let before = resource.revision(target.body().as_bytes());
    let mut toml = None;
    let sources = if path == codex::PROJECT_PATH {
        let report = codex::inspect(project, home).map_err(|_| EditError::Io)?;
        if report.sources[1].status != Status::Parsed
            || report.sources[1].revision.as_ref() != Some(&before)
        {
            return Err(EditError::Unsupported);
        }
        let sources = serde_json::to_value(&report.sources).map_err(|_| EditError::Io)?;
        toml = Some(report);
        sources
    } else {
        let report = settings::inspect(project, home).map_err(|_| EditError::Io)?;
        let source = report
            .sources
            .iter()
            .find(|s| s.layer == layer)
            .ok_or(EditError::Unsupported)?;
        if source.status != Status::Parsed || source.revision.as_ref() != Some(&before) {
            return Err(EditError::Unsupported);
        }
        serde_json::to_value(&report.sources).map_err(|_| EditError::Io)?
    };
    let (proposed, delta) = match edit {
        Edit::Codex {
            revision,
            key,
            value,
        } => {
            if revision != &before {
                return Err(EditError::Conflict);
            }
            if !toml.is_some_and(|r| r.resolutions.iter().any(|f| f.key == *key && f.editable)) {
                return Err(EditError::Unsupported);
            }
            codex::change(target.body(), *key, *value)?
        }
        Edit::Hook {
            revision, change, ..
        } => {
            if revision != &before {
                return Err(EditError::Conflict);
            }
            let report = hooks::inspect(project, home).map_err(|_| EditError::Io)?;
            let entry = report
                .sources
                .iter()
                .find(|s| s.runtime == crate::registry::Runtime::ClaudeCode && s.layer == layer)
                .filter(|s| s.revision.as_ref() == Some(&before))
                .ok_or(EditError::Conflict)?;
            hooks::edit::change(project, target.body(), entry, change)?
        }
        Edit::Set { key, value, .. } => change_setting(target.body(), *key, *value)?,
        Edit::Reconcile { backup, .. } => {
            let dir = recovery_dir(home, project, false)?.ok_or(EditError::Backup)?;
            let saved = load_backup(&dir, backup, project)?;
            if saved.info.layer != layer || saved.info.after == before {
                return Err(EditError::Conflict);
            }
            if let Delta::Codex { key, .. } = saved.info.delta
                && !toml.is_some_and(|r| r.resolutions.iter().any(|f| f.key == key && f.editable))
            {
                return Err(EditError::Unsupported);
            }
            (
                reconcile::undo(target.body(), &saved, &resource)?,
                saved.info.delta.reverse(),
            )
        }
        Edit::Restore { backup, .. } => {
            let dir = recovery_dir(home, project, false)?.ok_or(EditError::Backup)?;
            let saved = load_backup(&dir, backup, project)?;
            if saved.info.layer != layer || saved.info.after != before {
                return Err(EditError::Conflict);
            }
            (saved.original, saved.info.delta.reverse())
        }
    };
    let invalid = if path == codex::PROJECT_PATH {
        toml_edit::Document::parse(proposed.as_str()).is_err()
    } else {
        json_file::object(&proposed).is_err()
    };
    if proposed.len() as u64 > MAX_SETTINGS || invalid || delta.path(layer) != path {
        return Err(EditError::Unsupported);
    }
    let after = resource.revision(proposed.as_bytes());
    if let Delta::Hook {
        after: Some(script),
        ..
    } = &delta
        && hooks::resolve(project, script.interpreter, &script.path, script.base).as_ref()
            != Some(script)
    {
        return Err(EditError::Conflict);
    }
    let affected = if matches!(
        delta,
        Delta::Setting {
            key: Key::DisableAllHooks,
            ..
        } | Delta::Codex {
            key: codex::Field::Hooks,
            ..
        }
    ) {
        Some(
            hooks::inspect(project, home)
                .map_err(|_| EditError::Io)?
                .sources,
        )
    } else {
        None
    };
    // Bind the preview to all inspected layers, the original inode and the proposed bytes.
    let binding = serde_json::to_vec(&(
        &before,
        &after,
        target.identity(),
        matches!(edit, Edit::Reconcile { .. }),
        &sources,
        &delta,
        affected,
    ))
    .map_err(|_| EditError::Io)?;
    let token = resource.revision(&binding);
    Ok(Prepared {
        preview: Preview {
            layer,
            token,
            path,
            before,
            after,
            delta,
            restore: matches!(edit, Edit::Restore { .. } | Edit::Reconcile { .. }),
        },
        proposed,
    })
}

fn resolve(
    home: &Path,
    project: &Project,
    edit: &Edit,
) -> Result<(Target, &'static str), EditError> {
    if edit.layer() == Layer::User {
        return Err(EditError::UnsafePath);
    }
    let path = match edit {
        Edit::Codex { .. } => codex::PROJECT_PATH,
        Edit::Restore { layer, backup } | Edit::Reconcile { layer, backup } => {
            let dir = recovery_dir(home, project, false)?.ok_or(EditError::Backup)?;
            let stored = load_backup(&dir, backup, project)?;
            if *layer != stored.info.layer {
                return Err(EditError::Conflict);
            }
            stored.info.delta.path(*layer)
        }
        _ => edit.layer().path(),
    };
    Ok((Target::open(&project.root.join(path))?, path))
}

pub fn preview(home: &Path, project: &Project, edit: &Edit) -> Result<Preview, EditError> {
    let (target, path) = resolve(home, project, edit)?;
    Ok(prepare(home, project, &target, path, edit)?.preview)
}

pub fn apply(
    home: &Path,
    project: &Project,
    edit: &Edit,
    token: &RevisionId,
) -> Result<BackupInfo, EditError> {
    let (target, path) = resolve(home, project, edit)?;
    target.lock()?;
    let prepared = prepare(home, project, &target, path, edit)?;
    if &prepared.preview.token != token {
        return Err(EditError::Conflict);
    }
    let dir = recovery_dir(home, project, true)?.ok_or(EditError::Backup)?;
    let _recovery_lock = lock_recovery(&dir)?;
    let previous = list(home, project)?;
    let info = save_backup(&dir, &target, &prepared, project)?;
    // Verify that a readable protected copy exists before touching the source.
    load_backup(&dir, &info.id, project)?;
    target.install(&prepared.proposed)?;
    for old in previous.iter().skip(RECOVERY_LIMIT - 1) {
        fs::remove_file(dir.join(format!("{}.json", old.id)))
            .map_err(|_| EditError::RecoveryNeeded)?;
    }
    Ok(info)
}
