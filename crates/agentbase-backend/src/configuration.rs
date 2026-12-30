//! Project-only snapshot projection. A file on disk never proves runtime use.
//! No arbitrary strings survive projection, including command lines and paths.
use crate::{
    codex::{self, Field, Value},
    health::mcp,
    history::Snapshot,
    hooks::{self, Handler, Trigger},
    inventory::Inventory,
    local::{LocalError, Project, now_ms, read_small},
    model::{ResourceId, RevisionId},
    registry::Runtime,
    settings::{self, Key, Layer, Status},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::ErrorKind, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configuration {
    pub facts: BTreeMap<ResourceId, Fact>,
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub runtime: Runtime,
    pub layer: Layer,
    pub revision: RevisionId,
    pub detail: Detail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Detail {
    File,
    Claude {
        key: Key,
        value: bool,
    },
    Codex {
        key: Field,
        value: Value,
    },
    Hook {
        trigger: Trigger,
        handler: Handler,
        script: Option<RevisionId>,
    },
    Mcp {
        disabled: bool,
    },
    Instruction,
    WritableRoots {
        count: usize,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub id: ResourceId,
    pub before: Option<Fact>,
    pub after: Option<Fact>,
    pub executable: bool,
    pub review_expansion: bool,
}

fn failed(s: Status) -> bool {
    !matches!(s, Status::Parsed | Status::Missing)
}

pub fn capture(project: &Project, home: &Path, scan: &Inventory) -> Result<Snapshot, LocalError> {
    if scan.workspace != project.workspace {
        return Err(LocalError::Untrusted);
    }
    let claude = settings::inspect(project, home)?;
    let mut snapshot = Snapshot::from(scan).with_permissions(&claude);
    let codex = codex::inspect(project, home)?;
    let hooks = hooks::inspect(project, home)?;
    let servers = mcp::inspect(project, home);
    let (findings, mut incomplete, _) =
        crate::health::evaluate(project, scan, &claude, &codex, &hooks, &servers, false);
    let mut facts = BTreeMap::new();
    let ws = &project.workspace;
    for s in claude.sources.iter().filter(|s| s.layer != Layer::User) {
        incomplete |= failed(s.status);
        let Some(revision) = s.revision.as_ref() else {
            continue;
        };
        let file = Fact {
            runtime: Runtime::ClaudeCode,
            layer: s.layer,
            revision: revision.clone(),
            detail: Detail::File,
        };
        facts.insert(ws.resource(s.path), file.clone());
        for (&key, &value) in &s.values {
            let id = ws.resource(&format!("{}/{}", s.path, key.spelling()));
            facts.insert(
                id.clone(),
                Fact {
                    revision: id.revision(&[value as u8]),
                    detail: Detail::Claude { key, value },
                    ..file.clone()
                },
            );
        }
    }
    for s in codex
        .sources
        .into_iter()
        .filter(|s| s.layer == Layer::Project)
    {
        incomplete |= failed(s.status) || s.inline_hooks || s.has_profiles;
        let Some(revision) = s.revision else {
            continue;
        };
        let file = Fact {
            runtime: Runtime::Codex,
            layer: s.layer,
            revision,
            detail: Detail::File,
        };
        facts.insert(ws.resource(s.path), file.clone());
        for (key, value) in s.values {
            incomplete |= matches!(
                value,
                Value::Unsupported | Value::CustomProfile | Value::Granular
            );
            let id = ws.resource(&format!("{}/{key:?}", s.path));
            facts.insert(
                id.clone(),
                Fact {
                    revision: id.revision(&serde_json::to_vec(&value).expect("enum")),
                    detail: Detail::Codex { key, value },
                    ..file.clone()
                },
            );
        }
        if let Some((count, revision)) = s.extra_roots.zip(s.roots_revision) {
            facts.insert(
                ws.resource("codex/roots"),
                Fact {
                    revision,
                    detail: Detail::WritableRoots { count },
                    ..file
                },
            );
        }
    }
    for s in hooks.sources.into_iter().filter(|s| s.layer != Layer::User) {
        incomplete |= failed(s.status) || s.truncated || s.gaps > 0;
        if let Some(file) = facts.get(&ws.resource(s.path)) {
            incomplete |= Some(&file.revision) != s.revision.as_ref();
        } else if s.runtime == Runtime::ClaudeCode && s.revision.is_some() {
            incomplete = true;
        }
        for h in s.hooks {
            incomplete |= h.unrecognized;
            let detail = Detail::Hook {
                trigger: h.trigger,
                handler: h.handler,
                script: h.script.and_then(|s| s.revision),
            };
            let revision = h.id.revision(
                &serde_json::to_vec(&(&h.group_revision, &h.revision, &detail))
                    .expect("hook metadata"),
            );
            facts.insert(
                h.id,
                Fact {
                    revision,
                    layer: s.layer,
                    runtime: s.runtime,
                    detail,
                },
            );
        }
    }
    for s in servers.into_iter().filter(|s| s.layer == Layer::Project) {
        incomplete |= failed(s.status) || s.truncated;
        for server in s.servers {
            incomplete |= server.invalid;
            facts.insert(
                server.id,
                Fact {
                    revision: server.revision,
                    layer: s.layer,
                    runtime: s.runtime,
                    detail: Detail::Mcp {
                        disabled: server.disabled,
                    },
                },
            );
        }
    }
    for (runtime, path) in [
        (Runtime::ClaudeCode, "CLAUDE.md"),
        (Runtime::ClaudeCode, ".claude/CLAUDE.md"),
        (Runtime::ClaudeCode, "CLAUDE.local.md"),
        (Runtime::Codex, "AGENTS.md"),
        (Runtime::Codex, "AGENTS.override.md"),
    ] {
        match read_small(&project.root.join(path), settings::MAX_SETTINGS) {
            Ok(bytes) => {
                let id = ws.resource(path);
                let layer = if path == "CLAUDE.local.md" {
                    Layer::Local
                } else {
                    Layer::Project
                };
                facts.insert(
                    id.clone(),
                    Fact {
                        runtime,
                        layer,
                        revision: id.revision(&bytes),
                        detail: Detail::Instruction,
                    },
                );
            }
            Err(e) => incomplete |= e.kind() != ErrorKind::NotFound,
        }
    }
    // Instruction text is independently classified. Keep this projection
    // only if a fresh metadata read agrees on the exact content revision.
    snapshot.findings = Some(
        findings
            .iter()
            .filter(|f| {
                if f.family != crate::health::Family::Instructions {
                    return true;
                }
                let same = facts
                    .get(&f.reference)
                    .is_some_and(|fact| Some(&fact.revision) == f.revision.as_ref());
                incomplete |= !same;
                same
            })
            .map(crate::health::Issue::from)
            .collect(),
    );
    snapshot.configuration = Some(Configuration { facts, incomplete });
    snapshot.observed_at = now_ms()?;
    Ok(snapshot)
}

fn expands(before: Option<&Detail>, after: Option<&Detail>) -> bool {
    use Detail::*;
    match (before, after) {
        (
            _,
            Some(Claude {
                key: Key::DisableAllHooks,
                value: false,
            }),
        )
        | (
            Some(Claude {
                key: Key::DisableAllHooks,
                value: true,
            }),
            None,
        ) => true,
        (
            _,
            Some(Codex {
                key: Field::Sandbox | Field::Profile,
                value: Value::DangerFullAccess,
            }),
        ) => true,
        (
            Some(Codex {
                value: Value::DangerFullAccess,
                ..
            }),
            Some(Codex {
                value: Value::WorkspaceWrite,
                ..
            }),
        ) => false,
        (
            _,
            Some(Codex {
                key: Field::Sandbox | Field::Profile,
                value: Value::WorkspaceWrite,
            }),
        )
        | (
            _,
            Some(Codex {
                key: Field::Network | Field::Hooks,
                value: Value::Enabled,
            }),
        )
        | (
            _,
            Some(Codex {
                key: Field::Search,
                value: Value::Live,
            }),
        )
        | (
            Some(Codex {
                value: Value::ReadOnly | Value::Disabled,
                ..
            }),
            None,
        ) => true,
        (_, Some(Mcp { disabled: false })) => true,
        (_, Some(WritableRoots { count })) => *count > 0,
        _ => false,
    }
}

pub fn differences(before: &Snapshot, after: &Snapshot) -> Option<Vec<Difference>> {
    let a = &before.configuration.as_ref()?.facts;
    let b = &after.configuration.as_ref()?.facts;
    let ids = a
        .keys()
        .chain(b.keys())
        .collect::<std::collections::BTreeSet<_>>();
    Some(
        ids.into_iter()
            .filter_map(|id| {
                let old = a.get(id);
                let new = b.get(id);
                if old == new {
                    return None;
                }
                Some(Difference {
                    id: id.clone(),
                    before: old.cloned(),
                    after: new.cloned(),
                    executable: new.is_some_and(|f| {
                        matches!(
                            f.detail,
                            Detail::Hook {
                                handler: Handler::Command | Handler::McpTool | Handler::Http,
                                ..
                            }
                        )
                    }),
                    review_expansion: expands(old.map(|f| &f.detail), new.map(|f| &f.detail)),
                })
            })
            .collect(),
    )
}
