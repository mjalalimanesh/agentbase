//! One request per process over private pipes owned by the authenticated host.
//! No listener, command-line paths, prompts, credentials or diagnostics.
#![forbid(unsafe_code)]
mod observe;

use agentbase_backend::{
    comparison::compare,
    configuration::capture,
    context, inbox, inventory,
    local::{LocalError, Project, now_ms},
    model::{ResourceId, RevisionId},
    registry::REGISTRY,
    settings,
    storage::{Store, StoreError},
    traces::{self, TraceError},
};
#[cfg(target_os = "linux")]
use agentbase_backend::{
    directories,
    edits::{self, Edit, EditError, batch},
    profiles,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, Read};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum View {
    #[default]
    Activity,
    Inbox,
    Notices,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "action", deny_unknown_fields)]
enum Request {
    #[cfg(target_os = "linux")]
    Directories {
        version: u8,
        operation: directories::Operation,
    },
    Overview {
        version: u8,
        roots: Vec<(PathBuf, PathBuf)>,
        #[serde(default)]
        view: View,
    },
    Registry {
        version: u8,
    },
    Project {
        version: u8,
        parent: PathBuf,
        project: PathBuf,
        operation: Operation,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", deny_unknown_fields)]
enum Operation {
    Inventory {},
    Settings {},
    Hooks {},
    Health {},
    Inbox {},
    UpdateInbox {
        change: inbox::Change,
    },
    Context {},
    UpdatePin {
        change: context::pins::Change,
    },
    CodexSettings {},
    SettingsLayers {},
    #[cfg(target_os = "linux")]
    PreviewEdit {
        edit: Edit,
    },
    #[cfg(target_os = "linux")]
    ApplyEdit {
        edit: Edit,
        token: RevisionId,
    },
    #[cfg(target_os = "linux")]
    ProfileQuery {
        query: profiles::Query,
    },
    #[cfg(target_os = "linux")]
    ProfileWrite {
        operation: profiles::Write,
    },
    #[cfg(target_os = "linux")]
    ChangeSets {},
    #[cfg(target_os = "linux")]
    PreviewChanges {
        request: batch::Request,
    },
    #[cfg(target_os = "linux")]
    ApplyChanges {
        request: batch::Request,
        token: RevisionId,
    },
    #[cfg(target_os = "linux")]
    DeleteChanges {
        id: String,
    },
    #[cfg(target_os = "linux")]
    Backups {},
    #[cfg(target_os = "linux")]
    DeleteBackup {
        id: String,
    },
    History {},
    Activity {},
    Traces {},
    ShowTrace {
        project: ResourceId,
        id: ResourceId,
    },
    PreviewTrace {
        import: traces::Import,
    },
    ImportTrace {
        import: traces::Import,
        review: RevisionId,
        confirm: bool,
    },
    DeleteTrace {
        project: ResourceId,
        id: ResourceId,
        revision: RevisionId,
        confirm: bool,
    },
    Investigate {
        selection: agentbase_backend::investigation::Selection,
    },
    WorktreeBaselines {
        subject: agentbase_backend::model::SessionId,
        peer: PathBuf,
        confirm: bool,
    },
    InvestigateWorktree {
        selection: agentbase_backend::investigation::Selection,
        peer: PathBuf,
        confirm: bool,
    },
    CaptureWorktree {
        confirm: bool,
    },
    ActivityConsent {
        enabled: bool,
        #[serde(default)]
        connections: bool,
    },
    PurgeActivity {
        through: i64,
    },
    Capture {},
    Compare {
        from: i64,
        to: Option<i64>,
    },
    Purge {
        through: i64,
    },
}

#[derive(Debug, Error)]
enum Error {
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Edit(#[from] EditError),
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Directories(#[from] directories::Error),
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Profile(#[from] profiles::Error),
    #[error(transparent)]
    Local(#[from] LocalError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Trace(#[from] TraceError),
    #[error("Invalid request")]
    Invalid,
}

impl Error {
    fn response(&self) -> Value {
        let code = match self {
            #[cfg(target_os = "linux")]
            Error::Profile(error) => error.status(),
            #[cfg(target_os = "linux")]
            Error::Directories(error) => error.status(),
            #[cfg(target_os = "linux")]
            Error::Edit(EditError::UnsafePath) => 403,
            #[cfg(target_os = "linux")]
            Error::Edit(EditError::Conflict | EditError::Diverged | EditError::NoChange) => 409,
            #[cfg(target_os = "linux")]
            Error::Edit(EditError::Unsupported | EditError::Script | EditError::Full) => 422,
            Error::Local(LocalError::Untrusted)
            | Error::Store(
                StoreError::WrongWorkspace
                | StoreError::WorktreeRequired
                | StoreError::ConsentRequired,
            ) => 403,
            Error::Local(LocalError::Missing) | Error::Store(StoreError::Missing) => 404,
            Error::Trace(TraceError::Storage) => 503,
            Error::Trace(TraceError::Scope | TraceError::Consent) => 403,
            Error::Trace(TraceError::Missing) => 404,
            Error::Trace(TraceError::Stale | TraceError::Conflict) => 409,
            Error::Trace(_) => 422,
            Error::Invalid => 400,
            Error::Store(StoreError::Conflict) => 409,
            Error::Store(
                StoreError::Ineligible
                | StoreError::Limit
                | StoreError::InvalidPreferences
                | StoreError::InvalidException,
            ) => 422,
            _ => 503,
        };
        json!({ "version": 1, "status": code, "error": self.to_string() })
    }
}

fn handle(request: Request) -> Result<Value, Error> {
    let (mut root, op) = match request {
        #[cfg(target_os = "linux")]
        Request::Directories {
            version: 1,
            operation,
        } => {
            use directories::Operation as Action;
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or(StoreError::UnsafePath)?;
            return Ok(match operation {
                Action::List => json!(directories::list(&home)?),
                Action::Preview { revision, change } => {
                    json!(directories::preview(&home, &revision, &change)?)
                }
                Action::Apply {
                    revision,
                    change,
                    review,
                    confirm,
                } => json!(directories::apply(
                    &home, &revision, &change, &review, confirm
                )?),
            });
        }
        Request::Overview {
            version: 1,
            roots,
            view,
        } if roots.len() <= 200 => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or(StoreError::UnsafePath)?;
            let now = now_ms()?;
            let rows: Vec<_> = roots
                .into_iter()
                .map(|(parent, project)| {
                    #[cfg(target_os = "linux")]
                    directories::grant(&home, &parent)?;
                    let root = Project::open(&parent, &project).ok()?;
                    if matches!(view, View::Notices) {
                        inbox::notices(&home, &root, now)
                            .ok()
                            .map(|data| json!(data))
                    } else if matches!(view, View::Inbox) {
                        inbox::overview(&home, &root, now)
                            .ok()
                            .map(|data| json!(data))
                    } else {
                        agentbase_backend::activity::overview(&home, &root, now)
                            .ok()
                            .map(|data| json!(data))
                    }
                })
                .collect();
            return Ok(json!({"observedAt": now, "rows": rows}));
        }
        Request::Registry { version: 1 } => return Ok(json!(REGISTRY)),
        Request::Project {
            version: 1,
            parent,
            project,
            operation,
        } => {
            #[cfg(target_os = "linux")]
            {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .ok_or(StoreError::UnsafePath)?;
                directories::grant(&home, &parent).ok_or(LocalError::Untrusted)?;
            }
            (Project::open(&parent, &project)?, operation)
        }
        _ => return Err(Error::Invalid),
    };
    root.codex_home = std::env::var_os("CODEX_HOME").map(PathBuf::from);
    if matches!(op, Operation::Inventory {}) {
        return Ok(json!({
            "enabled": true,
            "inventory": inventory::scan(&root)?,
            "historySupported": cfg!(unix),
            "profilesSupported": cfg!(target_os = "linux"),
        }));
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .ok_or(StoreError::UnsafePath)?;
    match op {
        Operation::Context {} => {
            let pins = Store::existing(&home, &root.workspace)?
                .map(|store| store.pins())
                .transpose()?
                .unwrap_or_default();
            return Ok(json!(context::inspect(&root, &home, pins)?));
        }
        Operation::SettingsLayers {} => {
            use agentbase_backend::layers::{Roots, inspect};
            let dir = |name: &str| std::env::var_os(name).map(PathBuf::from);
            let roots = Roots {
                pi: dir("PI_CODING_AGENT_DIR"),
                dsh: dir("DSH_HOME"),
                copilot: dir("COPILOT_HOME"),
                hermes: dir("HERMES_HOME"),
                cline: dir("CLINE_DIR"),
                cline_data: dir("CLINE_DATA_DIR"),
            };
            return Ok(json!(inspect(&root, &home, &roots)?));
        }
        Operation::CodexSettings {} => {
            return Ok(json!(agentbase_backend::codex::inspect(&root, &home)?));
        }
        Operation::Health {} => {
            return Ok(json!(agentbase_backend::health::inspect(&root, &home)?));
        }
        Operation::Hooks {} => return Ok(json!(agentbase_backend::hooks::inspect(&root, &home)?)),
        Operation::Settings {} => return Ok(json!(settings::inspect(&root, &home)?)),
        #[cfg(target_os = "linux")]
        Operation::PreviewEdit { edit } => return Ok(json!(edits::preview(&home, &root, &edit)?)),
        #[cfg(target_os = "linux")]
        Operation::ApplyEdit { edit, token } => {
            return Ok(json!(edits::apply(&home, &root, &edit, &token)?));
        }
        #[cfg(target_os = "linux")]
        Operation::ProfileQuery { query } => return Ok(profiles::query(&home, &root, query)?),
        #[cfg(target_os = "linux")]
        Operation::ProfileWrite { operation } => {
            return Ok(profiles::write(&home, &root, operation)?);
        }
        #[cfg(target_os = "linux")]
        Operation::ChangeSets {} => return Ok(json!(batch::list(&home, &root)?)),
        #[cfg(target_os = "linux")]
        Operation::PreviewChanges { request } => {
            return Ok(json!(batch::preview(&home, &root, &request)?));
        }
        #[cfg(target_os = "linux")]
        Operation::ApplyChanges { request, token } => {
            return Ok(json!(batch::apply(&home, &root, &request, &token)?));
        }
        #[cfg(target_os = "linux")]
        Operation::DeleteChanges { id } => {
            batch::delete(&home, &root, &id)?;
            return Ok(json!({"deleted":true}));
        }
        #[cfg(target_os = "linux")]
        Operation::Backups {} => return Ok(json!(edits::list(&home, &root)?)),
        #[cfg(target_os = "linux")]
        Operation::DeleteBackup { id } => {
            edits::delete(&home, &root, &id)?;
            return Ok(json!({ "deleted": true }));
        }
        _ => {}
    }
    let mut store = Store::open(&home, &root.workspace)?;
    let now = now_ms()?;
    match op {
        Operation::History {} => Ok(json!(store.list(now)?)),
        Operation::UpdatePin { change } => {
            let report = context::inspect(&root, &home, store.pins()?)?;
            store.update_pin(&change, &report)?;
            Ok(json!({"updated":true}))
        }
        Operation::Activity {} => Ok(json!(store.activity(now)?)),
        Operation::Traces {} => Ok(json!(store.traces(now)?)),
        Operation::ShowTrace { project, id } => Ok(json!(store.trace(&project, &id, now)?)),
        Operation::PreviewTrace { import } => Ok(json!(store.preview_trace(&import, now)?)),
        Operation::ImportTrace {
            import,
            review,
            confirm: true,
        } => Ok(json!(store.import_trace(&import, &review, now)?)),
        Operation::DeleteTrace {
            project,
            id,
            revision,
            confirm: true,
        } => {
            store.delete_trace(&project, &id, &revision, now)?;
            Ok(json!({"deleted":true}))
        }
        Operation::Inbox {} => {
            let health = agentbase_backend::health::inspect(&root, &home)?;
            Ok(json!(store.inbox(now_ms()?, Some(&health))?))
        }
        Operation::UpdateInbox { change } => {
            let health = agentbase_backend::health::inspect(&root, &home)?;
            Ok(json!(store.update_inbox(
                now_ms()?,
                Some(&health),
                change
            )?))
        }
        Operation::Investigate { selection } => Ok(json!(store.investigate(&selection, now)?)),
        Operation::WorktreeBaselines {
            subject,
            peer,
            confirm: true,
        } => Ok(json!(
            store.worktree_baselines(&home, &root, &peer, &subject, now)?
        )),
        Operation::InvestigateWorktree {
            selection,
            peer,
            confirm: true,
        } => Ok(json!(
            store.investigate_worktree(&home, &root, &peer, &selection, now)?
        )),
        Operation::CaptureWorktree { confirm: true } => {
            let (snapshot, inventory) = store.save_worktree(&root, &home)?;
            Ok(json!({"snapshot":snapshot,"inventory":inventory}))
        }
        Operation::ActivityConsent {
            enabled,
            connections,
        } => Ok(json!(store.set_collection(enabled, connections)?)),
        Operation::PurgeActivity { through } if through > 0 => {
            Ok(json!({ "deleted":store.purge_activity(through)? }))
        }
        Operation::Capture {} => {
            let inventory = inventory::scan(&root)?;
            let saved = store.save(&capture(&root, &home, &inventory)?)?;
            Ok(json!({ "snapshot": saved, "inventory": inventory }))
        }
        Operation::Compare { from, to } if from > 0 && to.is_none_or(|id| id > 0) => {
            let before = store.load(from, now)?;
            let after = match to {
                Some(id) => store.load(id, now)?,
                None => capture(&root, &home, &inventory::scan(&root)?)?,
            };
            Ok(json!(compare(&before, &after)?))
        }
        Operation::Purge { through } if through > 0 => {
            Ok(json!({ "deleted": store.purge_history(through)? }))
        }
        _ => Err(Error::Invalid),
    }
}

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().unwrap_or_default())
        .collect();
    if !args.is_empty() {
        if let Err(message) = observe::run(&args) {
            // A hook must never return a blocking exit code or emit decisions.
            if args.get(1).is_some_and(|s| s == "claude-hook") {
                std::process::exit(1);
            }
            eprintln!("{message}");
            std::process::exit(2);
        }
        return;
    }
    const LIMIT: u64 = 1024 * 1024;
    let mut input = Vec::new();
    let result = match io::stdin().take(LIMIT + 1).read_to_end(&mut input) {
        Ok(n) if n <= LIMIT as usize => serde_json::from_slice(&input)
            .map_err(|_| Error::Invalid)
            .and_then(handle),
        _ => Err(Error::Invalid),
    };
    let output = match result {
        Ok(data) => json!({ "version": 1, "data": data }),
        Err(error) => error.response(),
    };
    if serde_json::to_writer(io::stdout().lock(), &output).is_err() {
        std::process::exit(1);
    }
}
