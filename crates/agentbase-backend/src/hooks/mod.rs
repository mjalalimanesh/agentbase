//! Passive classification of standalone Codex and Claude Code settings hooks.
mod command;
#[cfg(target_os = "linux")]
pub mod edit;
pub(crate) use command::resolve;
pub use command::{Base, Interpreter, Script, TargetStatus};

use crate::json_file::{self, SyntaxError};
use crate::local::{LocalError, Project, now_ms, read_small};
use crate::model::{ResourceId, RevisionId};
use crate::registry::Runtime;
use crate::settings::{Layer, MAX_SETTINGS, Status};
use jsonc_parser::ast::{Object, Value};
use jsonc_parser::common::Ranged;
use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, path::Path};

const MAX_HANDLERS: usize = 128;
const MAX_GROUPS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handler {
    Command,
    Http,
    McpTool,
    Prompt,
    Agent,
    Unknown,
}

impl Handler {
    fn parse(handler: &Object<'_>) -> Self {
        match handler.get_string("type").map(|s| s.value.as_ref()) {
            Some("command") => Self::Command,
            Some("http") => Self::Http,
            Some("mcp_tool") => Self::McpTool,
            Some("prompt") => Self::Prompt,
            Some("agent") => Self::Agent,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Matcher {
    Any,
    Bash,
    Edit,
    Write,
    Read,
    EditOrWrite,
    Custom,
}

impl Matcher {
    pub fn expression(self) -> Option<&'static str> {
        match self {
            Self::Bash => Some("Bash"),
            Self::Edit => Some("Edit"),
            Self::Write => Some("Write"),
            Self::Read => Some("Read"),
            Self::EditOrWrite => Some("Edit|Write"),
            _ => None,
        }
    }
    fn parse(value: Option<&Value<'_>>) -> Self {
        let Some(value) = value else { return Self::Any };
        let Some(lit) = value.as_string_lit() else {
            return Self::Custom;
        };
        match lit.value.as_ref() {
            "" | "*" | ".*" => Self::Any,
            "Bash" => Self::Bash,
            "Write" => Self::Write,
            "Edit" => Self::Edit,
            "Read" => Self::Read,
            "Edit|Write" => Self::EditOrWrite,
            _ => Self::Custom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    SessionStart,
    SessionEnd,
    UserPromptSubmit,
    PreToolUse,
    PermissionRequest,
    PostToolUse,
    PostToolUseFailure,
    PreCompact,
    PostCompact,
    Stop,
    StopFailure,
    SubagentStart,
    SubagentStop,
    Notification,
    WorktreeCreate,
    WorktreeRemove,
    TaskCompleted,
    TeammateIdle,
    Unknown,
}

impl Trigger {
    fn parse(name: &str) -> Self {
        serde_json::from_value(serde_json::Value::String(name.to_owned())).unwrap_or(Self::Unknown)
    }
    pub fn tool_matcher(self) -> bool {
        matches!(
            self,
            Self::PreToolUse
                | Self::PostToolUse
                | Self::PostToolUseFailure
                | Self::PermissionRequest
        )
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    pub(crate) declaration: crate::model::DigestId,
    pub id: ResourceId,
    pub revision: RevisionId,
    #[serde(skip)]
    pub(crate) group_revision: RevisionId,
    pub trigger: Trigger,
    pub matcher: Matcher,
    pub conditional: bool,
    pub condition_tool: Option<Matcher>,
    pub custom_directory: bool,
    pub handler: Handler,
    pub script: Option<Script>,
    pub editable: bool,
    pub unrecognized: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub runtime: Runtime,
    pub layer: Layer,
    pub path: &'static str,
    pub status: Status,
    #[serde(skip)]
    pub(crate) credential: bool,
    pub revision: Option<RevisionId>,
    pub hooks: Vec<Hook>,
    pub gaps: usize,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub observed_at: u64,
    pub sources: Vec<Source>,
}

fn hook_id(project: &Project, path: &str, name: &str, group: usize, handler: usize) -> ResourceId {
    project
        .workspace
        .resource(&format!("hook/v1/{path}/{name}/{group}/{handler}"))
}

fn collect(source: &mut Source, project: &Project, body: &str) -> Result<(), SyntaxError> {
    let root = json_file::object(body)?;
    let Some(raw) = root.get("hooks") else {
        return Ok(());
    };
    let hooks = raw.value.as_object().ok_or(SyntaxError::Invalid)?;
    let mut groups_seen = 0;
    'events: for prop in &hooks.properties {
        let name = prop.name.as_str();
        let trigger = Trigger::parse(name);
        let Some(groups) = prop.value.as_array() else {
            source.gaps += 1;
            continue;
        };
        for (g, value) in groups.elements.iter().enumerate() {
            groups_seen += 1;
            if groups_seen > MAX_GROUPS {
                source.truncated = true;
                break 'events;
            }
            let Some(group) = value.as_object() else {
                source.gaps += 1;
                continue;
            };
            let matcher = Matcher::parse(group.get("matcher").map(|p| &p.value));
            let Some(handlers) = group.get_array("hooks") else {
                source.gaps += 1;
                continue;
            };
            // Track group conditions independently of sibling commands.
            let fields: Vec<_> = group
                .properties
                .iter()
                .filter(|p| p.name.as_str() != "hooks")
                .map(|p| &body[p.start()..p.end()])
                .collect();
            let group_revision = project
                .workspace
                .resource(source.path)
                .revision(&serde_json::to_vec(&fields).expect("source fragments"));
            for (h, raw) in handlers.elements.iter().enumerate() {
                if source.hooks.len() >= MAX_HANDLERS {
                    source.truncated = true;
                    break 'events;
                }
                let Some(item) = raw.as_object() else {
                    source.gaps += 1;
                    continue;
                };
                let id = hook_id(project, source.path, name, g, h);
                let revision = id.revision(&body.as_bytes()[raw.start()..raw.end()]);
                let handler = Handler::parse(item);
                let script = command::analyze(project, item);
                let conditional = item.get("if").is_some();
                let condition_tool = item.get_string("if").and_then(|lit| {
                    let verb = lit.value.split('(').next()?;
                    match verb {
                        "Bash" => Some(Matcher::Bash),
                        "Edit" => Some(Matcher::Edit),
                        "Write" => Some(Matcher::Write),
                        "Read" => Some(Matcher::Read),
                        _ => None,
                    }
                });
                let custom_directory = item.get("cwd").is_some() || group.get("cwd").is_some();
                let unrecognized = custom_directory
                    || handler == Handler::Unknown
                    || trigger == Trigger::Unknown
                    || matcher == Matcher::Custom
                    || (handler == Handler::Command && script.is_none())
                    || (source.runtime == Runtime::Codex
                        && !matches!(handler, Handler::Command | Handler::McpTool));
                let editable = cfg!(target_os = "linux")
                    && source.runtime == Runtime::ClaudeCode
                    && source.layer != Layer::User
                    && !unrecognized
                    && !conditional
                    && script.is_some()
                    && item.get("shell").is_none()
                    && item.get("args").is_none();
                source.hooks.push(Hook {
                    #[cfg(target_os = "linux")]
                    declaration: crate::model::DigestId::derive(&[
                        b"hook-declaration/v1",
                        name.as_bytes(),
                        &serde_json::to_vec(&fields).expect("source fragments"),
                        &body.as_bytes()[raw.start()..raw.end()],
                    ]),
                    group_revision: group_revision.clone(),
                    id,
                    revision,
                    trigger,
                    matcher,
                    conditional,
                    condition_tool,
                    custom_directory,
                    handler,
                    script,
                    editable,
                    unrecognized,
                });
            }
        }
    }
    Ok(())
}

pub fn inspect(project: &Project, home: &Path) -> Result<Report, LocalError> {
    let mut sources = vec![];
    for (runtime, layer, path) in [
        (Runtime::ClaudeCode, Layer::User, Layer::User.path()),
        (Runtime::ClaudeCode, Layer::Project, Layer::Project.path()),
        (Runtime::ClaudeCode, Layer::Local, Layer::Local.path()),
        (
            Runtime::Codex,
            Layer::User,
            if project.codex_home.is_some() {
                "$CODEX_HOME/hooks.json"
            } else {
                "~/.codex/hooks.json"
            },
        ),
        (Runtime::Codex, Layer::Project, ".codex/hooks.json"),
    ] {
        let file = if runtime == Runtime::Codex && layer == Layer::User {
            crate::codex::user_root(project, home).join("hooks.json")
        } else if let Some(relative) = path.strip_prefix("~/") {
            home.join(relative)
        } else {
            project.root.join(path)
        };
        let mut source = Source {
            runtime,
            layer,
            path,
            status: Status::Missing,
            revision: None,
            credential: false,
            hooks: vec![],
            gaps: 0,
            truncated: false,
        };
        match read_small(&file, MAX_SETTINGS) {
            Ok(bytes) => {
                source.credential =
                    std::str::from_utf8(&bytes).is_ok_and(crate::health::credentials::detected);
                source.revision = Some(project.workspace.resource(path).revision(&bytes));
                source.status = match std::str::from_utf8(&bytes)
                    .map_err(|_| SyntaxError::Invalid)
                    .and_then(|body| collect(&mut source, project, body))
                {
                    Ok(()) => Status::Parsed,
                    Err(SyntaxError::Invalid) => Status::Invalid,
                    Err(SyntaxError::Ambiguous) => Status::Ambiguous,
                };
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => source.status = Status::Unreadable,
        }
        sources.push(source);
    }
    Ok(Report {
        observed_at: now_ms()?,
        sources,
    })
}
