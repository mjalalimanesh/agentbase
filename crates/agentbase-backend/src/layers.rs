//! Fixed scalar projections for additional read-only settings integrations.
//! Only enumerated values cross the adapter. Never resolve interpolations,
//! follow includes, fetch schemas, or assume the runtime trusts the workspace.
use crate::{
    json_file::{self, SyntaxError},
    local::{LocalError, Project, now_ms, read_small},
    model::RevisionId,
    registry::{Family, REGISTRY, Runtime},
    settings::{Layer, MAX_SETTINGS, Status},
};
use jsonc_parser::ast::Object;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Value {
    #[serde(rename = "true")]
    True,
    #[serde(rename = "false")]
    False,
    Ask,
    Always,
    Never,
    Auto,
    Notify,
    Disable,
    Unsupported,
}

#[derive(Clone, Copy)]
struct Field {
    key: &'static str,
    user_only: bool,
}
impl Field {
    const fn setting(key: &'static str) -> Self {
        Self {
            key,
            user_only: false,
        }
    }
    const fn global(key: &'static str) -> Self {
        Self {
            key,
            user_only: true,
        }
    }

    fn read(self, root: &Object<'_>) -> Option<Value> {
        let mut parts = self.key.split('.').peekable();
        let mut object = root;
        while let Some(name) = parts.next() {
            let value = &object.get(name)?.value;
            if parts.peek().is_some() {
                let Some(next) = value.as_object() else {
                    return Some(Value::Unsupported);
                };
                object = next;
                continue;
            }
            use Value::*;
            let text = value.as_string_lit().map(|v| v.value.as_ref());
            return Some(match (self.key, text) {
                ("update", Some("auto")) => Auto,
                ("update", Some("disable")) => Disable,
                ("update", Some("notify")) => Notify,
                ("defaultProjectTrust", Some("ask")) => Ask,
                ("defaultProjectTrust", Some("never")) => Never,
                ("defaultProjectTrust", Some("always")) => Always,
                ("update" | "defaultProjectTrust", _) => Unsupported,
                _ => match value.as_boolean_lit().map(|v| v.value) {
                    Some(true) => True,
                    Some(false) => False,
                    None => Unsupported,
                },
            });
        }
        None
    }
}

const PI: &[Field] = &[
    Field::global("defaultProjectTrust"),
    Field::setting("compaction.enabled"),
    Field::setting("hideThinkingBlock"),
];
const GEMINI: &[Field] = &[
    Field::setting("tools.sandboxNetworkAccess"),
    Field::setting("security.disableYoloMode"),
    Field::setting("general.checkpointing.enabled"),
    Field::setting("privacy.usageStatisticsEnabled"),
];
const OPENCODE: &[Field] = &[
    Field::global("update"),
    Field::setting("snapshots"),
    Field::setting("compaction.auto"),
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: String,
    pub layer: Layer,
    pub priority: u8,
    pub status: Status,
    pub revision: Option<RevisionId>,
    pub values: BTreeMap<&'static str, Value>,
    pub extended_syntax: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub key: &'static str,
    pub user_only: bool,
    pub winner: Option<String>,
    pub value: Option<Value>,
    pub conflict: bool,
    pub incomplete: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integration {
    pub runtime: Runtime,
    pub sources: Vec<Source>,
    pub resolutions: Vec<Resolution>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub observed_at: u64,
    pub integrations: Vec<Integration>,
    pub unsupported: Vec<Runtime>,
}

struct Location {
    path: String,
    file: PathBuf,
    layer: Layer,
    priority: u8,
}

impl Location {
    fn project(project: &Project, path: &str, priority: u8) -> Self {
        Self {
            path: path.to_owned(),
            file: project.root.join(path),
            layer: Layer::Project,
            priority,
        }
    }
    fn user(path: &str, file: PathBuf) -> Self {
        Self {
            path: path.to_owned(),
            file,
            layer: Layer::User,
            priority: 0,
        }
    }
    fn inspect(self, project: &Project, fields: &[Field], allow_extended: bool) -> Source {
        let mut source = Source {
            path: self.path,
            layer: self.layer,
            priority: self.priority,
            status: Status::Unreadable,
            revision: None,
            values: BTreeMap::new(),
            extended_syntax: false,
        };
        if !self.file.is_absolute() {
            return source;
        }
        let bytes = match read_small(&self.file, MAX_SETTINGS) {
            Ok(v) => v,
            Err(e) => {
                if e.kind() == ErrorKind::NotFound {
                    source.status = Status::Missing;
                }
                return source;
            }
        };
        source.revision = Some(project.workspace.resource(&source.path).revision(&bytes));
        source.status = Status::Invalid;
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return source;
        };
        let root = match json_file::object(text) {
            Ok(root) => root,
            Err(e) => {
                if e == SyntaxError::Ambiguous {
                    source.status = Status::Ambiguous;
                }
                return source;
            }
        };
        source.extended_syntax = serde_json::from_str::<serde_json::Value>(text).is_err();
        if source.extended_syntax && !allow_extended {
            return source;
        }
        source.status = Status::Parsed;
        for field in fields {
            if let Some(value) = field.read(&root) {
                source.values.insert(field.key, value);
            }
        }
        source
    }
}

fn resolve(sources: &[Source], field: Field) -> Resolution {
    let mut result = Resolution {
        key: field.key,
        user_only: field.user_only,
        winner: None,
        value: None,
        conflict: false,
        incomplete: false,
    };
    let mut values = BTreeSet::new();
    for layer in sources.chunk_by(|a, b| a.priority == b.priority) {
        if field.user_only && layer[0].layer != Layer::User {
            continue;
        }
        let present: Vec<_> = layer
            .iter()
            .filter(|s| s.status != Status::Missing)
            .collect();
        if present.is_empty() {
            continue;
        }
        for source in &present {
            if let Some(&v) = source.values.get(field.key)
                && v != Value::Unsupported
            {
                values.insert(v);
            }
        }
        // Two sibling JSON/JSONC names represent one precedence level.
        // Without a tested tie-break, a lower winner cannot be established.
        if present.len() > 1
            || present[0].status != Status::Parsed
            || present[0].values.get(field.key) == Some(&Value::Unsupported)
        {
            result.incomplete = true;
            result.value = None;
            result.winner = None;
            continue;
        }
        if let Some(&value) = present[0].values.get(field.key) {
            result.winner = Some(present[0].path.clone());
            result.value = Some(value);
        }
    }
    result.conflict = values.len() > 1;
    result
}

fn integration(
    project: &Project,
    runtime: Runtime,
    fields: &[Field],
    paths: Vec<Location>,
) -> Integration {
    let sources: Vec<_> = paths
        .into_iter()
        .map(|l| l.inspect(project, fields, runtime == Runtime::Opencode))
        .collect();
    let resolutions = fields.iter().map(|f| resolve(&sources, *f)).collect();
    Integration {
        runtime,
        sources,
        resolutions,
    }
}

pub fn inspect(
    project: &Project,
    home: &Path,
    pi_root: Option<&Path>,
) -> Result<Report, LocalError> {
    let pi = match pi_root {
        Some(path) => Location::user(
            "$PI_CODING_AGENT_DIR/settings.json",
            path.join("settings.json"),
        ),
        None => Location::user(
            "~/.pi/agent/settings.json",
            home.join(".pi/agent/settings.json"),
        ),
    };
    let mut opencode = vec![];
    for level in 0..3 {
        for name in ["opencode.json", "opencode.jsonc"] {
            opencode.push(match level {
                0 => Location::user(
                    &format!("~/.config/opencode/{name}"),
                    home.join(".config/opencode").join(name),
                ),
                1 => Location::project(project, name, 1),
                _ => Location::project(project, &format!(".opencode/{name}"), 2),
            });
        }
    }
    let integrations = vec![
        integration(project, Runtime::Opencode, OPENCODE, opencode),
        integration(
            project,
            Runtime::Pi,
            PI,
            vec![pi, Location::project(project, ".pi/settings.json", 1)],
        ),
        integration(
            project,
            Runtime::GeminiCli,
            GEMINI,
            vec![
                Location::user(
                    "~/.gemini/settings.json",
                    home.join(".gemini/settings.json"),
                ),
                Location::project(project, ".gemini/settings.json", 1),
            ],
        ),
    ];
    Ok(Report {
        observed_at: now_ms()?,
        integrations,
        unsupported: REGISTRY
            .iter()
            .filter(|a| !a.read.contains(&Family::Settings))
            .map(|a| a.id)
            .collect(),
    })
}
