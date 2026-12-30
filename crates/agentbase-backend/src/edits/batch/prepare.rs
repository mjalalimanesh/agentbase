use super::super::{change_setting, reconcile};
use super::*;
use crate::{
    hooks, json_file,
    settings::{self, MAX_SETTINGS, Status},
};
use jsonc_parser::common::Ranged;
use std::collections::BTreeMap;

struct Sources {
    claude: settings::SettingsReport,
    codex: codex::Report,
}

impl Sources {
    fn matches(&self, dest: Destination, revision: &RevisionId) -> bool {
        match dest {
            Destination::Codex => self.codex.sources.iter().any(|s| {
                s.layer == Layer::Project
                    && s.status == Status::Parsed
                    && s.revision.as_ref() == Some(revision)
            }),
            _ => self.claude.sources.iter().any(|s| {
                s.layer == dest.layer()
                    && s.status == Status::Parsed
                    && s.revision.as_ref() == Some(revision)
            }),
        }
    }
    fn editable(&self, key: codex::Field) -> bool {
        self.codex
            .resolutions
            .iter()
            .any(|r| r.key == key && r.editable)
    }
}

fn remove(text: &str, key: Key) -> Result<(String, Delta), EditError> {
    let root = json_file::object(text).map_err(|_| EditError::Unsupported)?;
    let index = root
        .properties
        .iter()
        .position(|p| p.name.as_str() == key.spelling())
        .ok_or(EditError::NoChange)?;
    let value = root.properties[index]
        .value
        .as_boolean_lit()
        .ok_or(EditError::Unsupported)?
        .value;
    let output = json_file::remove(text, &root.properties, index, root.end())
        .map_err(|_| EditError::Unsupported)?;
    Ok((
        output,
        Delta::Setting {
            key,
            before: Some(value),
            after: None,
        },
    ))
}

fn validate(text: &str, dest: Destination) -> Result<(), EditError> {
    if text.len() as u64 > MAX_SETTINGS
        || if dest == Destination::Codex {
            toml_edit::Document::parse(text).is_err()
        } else {
            json_file::object(text).is_err()
        }
    {
        return Err(EditError::Unsupported);
    }
    Ok(())
}

fn update(
    project: &Project,
    sources: &Sources,
    changes: &[Change],
    skipped: &mut Vec<Skipped>,
) -> Result<Vec<Proposed>, EditError> {
    if changes.len() > 10 {
        return Err(EditError::Unsupported);
    }
    let mut groups = BTreeMap::<_, BTreeMap<_, _>>::new();
    for c in changes {
        let key = match c {
            Change::Set { key, .. } | Change::Unset { key, .. } => format!("{key:?}"),
            Change::Codex { key, .. } => format!("{key:?}"),
        };
        if groups
            .entry(c.destination()?)
            .or_default()
            .insert(key, c)
            .is_some()
        {
            return Err(EditError::Unsupported);
        }
    }
    let mut writes = vec![];
    for (destination, entries) in groups {
        let target = destination.open(project)?;
        let resource = project.workspace.resource(destination.path());
        let before = resource.revision(target.body().as_bytes());
        if !sources.matches(destination, &before) {
            return Err(EditError::Unsupported);
        }
        let mut proposed = target.body().to_owned();
        let mut deltas = vec![];
        for entry in entries.into_values() {
            let change = match *entry {
                Change::Set { key, value, .. } => change_setting(&proposed, key, value),
                Change::Unset { key, .. } => remove(&proposed, key),
                Change::Codex { key, value } if sources.editable(key) => {
                    codex::change(&proposed, key, value)
                }
                _ => return Err(EditError::Unsupported),
            };
            match change {
                Ok((text, delta)) => {
                    proposed = text;
                    deltas.push(delta);
                }
                Err(EditError::NoChange) => continue,
                Err(e) => return Err(e),
            }
        }
        if deltas.is_empty() {
            skipped.push(Skipped {
                destination,
                reason: Reason::Unchanged,
            });
            continue;
        }
        validate(&proposed, destination)?;
        let change = FileChange {
            destination,
            before,
            after: resource.revision(proposed.as_bytes()),
            changes: deltas,
            selective: false,
        };
        writes.push(Proposed {
            target,
            change,
            proposed,
        });
    }
    Ok(writes)
}

fn restore_one(project: &Project, sources: &Sources, saved: SavedFile) -> Result<Proposed, Reason> {
    let destination = saved.change.destination;
    if matches!(saved.progress, Progress::Untouched | Progress::Restored) {
        return Err(Reason::Untouched);
    }
    let target = destination.open(project).map_err(|_| Reason::Unavailable)?;
    let resource = project.workspace.resource(destination.path());
    let before = resource.revision(target.body().as_bytes());
    if before == saved.change.before {
        return Err(Reason::AlreadyPrior);
    }
    if !sources.matches(destination, &before) {
        return Err(Reason::Unavailable);
    }
    let selective = before != saved.change.after;
    let proposed = if selective {
        // After a crash mid-exchange the writer's progress is uncertain.
        // Only a complete match can authorize recovery of that file.
        if saved.progress != Progress::Installed {
            return Err(Reason::Diverged);
        }
        let mut text = target.body().to_owned();
        for (delta, stamp) in saved.change.changes.iter().zip(&saved.stamps).rev() {
            if matches!(delta,Delta::Codex{key,..} if !sources.editable(*key)) {
                return Err(Reason::Diverged);
            }
            text = reconcile::undo_component(&text, &saved.original, delta, &resource, Some(stamp))
                .map_err(|_| Reason::Diverged)?;
        }
        text
    } else {
        saved.original
    };
    validate(&proposed, destination).map_err(|_| Reason::Unavailable)?;
    let changes = saved
        .change
        .changes
        .iter()
        .rev()
        .map(Delta::reverse)
        .collect();
    let change = FileChange {
        destination,
        before,
        after: resource.revision(proposed.as_bytes()),
        changes,
        selective,
    };
    Ok(Proposed {
        target,
        change,
        proposed,
    })
}

pub(super) fn plan(home: &Path, project: &Project, request: &Request) -> Result<Plan, EditError> {
    let sources = Sources {
        claude: settings::inspect(project, home).map_err(|_| EditError::Io)?,
        codex: codex::inspect(project, home).map_err(|_| EditError::Io)?,
    };
    let mut skipped = vec![];
    let writes = match request {
        Request::Update { changes } => update(project, &sources, changes, &mut skipped)?,
        Request::Restore { id } => {
            let dir = journal::directory(home, project, false)?.ok_or(EditError::Backup)?;
            let item = journal::load(&dir, project, id)?;
            item.files
                .into_iter()
                .filter_map(|file| {
                    let destination = file.change.destination;
                    match restore_one(project, &sources, file) {
                        Ok(p) => Some(p),
                        Err(reason) => {
                            skipped.push(Skipped {
                                destination,
                                reason,
                            });
                            None
                        }
                    }
                })
                .collect()
        }
    };
    let hooks = hooks::inspect(project, home).map_err(|_| EditError::Io)?;
    let files = writes.iter().map(|p| p.change.clone()).collect::<Vec<_>>();
    let identities = writes
        .iter()
        .map(|p| p.target.identity())
        .collect::<Vec<_>>();
    let body = serde_json::to_vec(&(
        request,
        &files,
        &skipped,
        identities,
        &sources.claude.sources,
        &sources.codex.sources,
        &hooks.sources,
    ))
    .map_err(|_| EditError::Io)?;
    let token = project.workspace.resource("changes/v1").revision(&body);
    // A restored switch can expose the same local handlers as a new setting.
    let enables = |runtime| {
        files
            .iter()
            .flat_map(|f| &f.changes)
            .any(|delta| match delta {
                Delta::Setting {
                    key: Key::DisableAllHooks,
                    after,
                    ..
                } => runtime == crate::registry::Runtime::ClaudeCode && *after != Some(true),
                Delta::Codex {
                    key: codex::Field::Hooks,
                    after: codex::Value::Enabled,
                    ..
                } => runtime == crate::registry::Runtime::Codex,
                _ => false,
            })
    };
    let enabling = hooks
        .sources
        .into_iter()
        .filter(|s| enables(s.runtime) && s.status != Status::Missing)
        .collect();
    let inline_hooks = enables(crate::registry::Runtime::Codex)
        && sources.codex.sources.iter().any(|s| s.inline_hooks);
    Ok(Plan {
        preview: Preview {
            enabling,
            inline_hooks,
            token,
            files,
            skipped,
        },
        writes,
    })
}
