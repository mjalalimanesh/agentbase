//! Allowlist projection at the boundary. Never serialize or log input records.
use super::{Event, Kind, Outcome, Source, Tool, Usage};
use crate::model::{ResourceId, Session, Workspace};
use crate::registry::Runtime;
use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;

const MAX_INPUT: usize = 1024 * 1024;
const MAX_CALLS: usize = 1024;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AdapterError {
    #[error("Unsupported activity source")]
    Unsupported,
    #[error("Expected a session start record")]
    MissingStart,
    #[error("Session identifier changed during collection")]
    MixedSessions,
    #[error("Invalid runtime record")]
    Invalid,
}

pub struct Adapter {
    source: Source,
    runtime: Runtime,
    workspace: Workspace,
    session: Option<Session>,
    sequence: u64,
    calls: BTreeMap<ResourceId, Tool>,
    terminal: bool,
}

pub(super) fn identifier(value: &Value) -> Result<&str, AdapterError> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        .ok_or(AdapterError::Invalid)
}

pub(super) fn number(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n| *n <= MAX_SAFE_INTEGER)
}

pub(super) fn tool(name: &str) -> Tool {
    match name {
        "Bash" | "PowerShell" | "command_execution" => Tool::Shell,
        "Read" => Tool::Read,
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" | "file_change" => Tool::Write,
        "Glob" | "Grep" => Tool::Search,
        "WebFetch" | "WebSearch" | "web_search" => Tool::Network,
        "Agent" | "Task" | "collab_tool_call" => Tool::Agent,
        "mcp_tool_call" => Tool::Mcp,
        n if n.starts_with("mcp__") => Tool::Mcp,
        _ => Tool::Other,
    }
}

fn usage(value: &Value) -> Option<Usage> {
    let u = &value["usage"];
    let stats = Usage {
        input_tokens: number(&u["input_tokens"]),
        output_tokens: number(&u["output_tokens"]),
        cached_tokens: number(&u["cached_input_tokens"])
            .or_else(|| number(&u["cache_read_input_tokens"])),
        cost_micros_usd: value["total_cost_usd"]
            .as_f64()
            .filter(|n| (0.0..=1_000_000.0).contains(n))
            .map(|n| (n * 1_000_000.0).round() as u64),
    };
    (stats != Usage::default()).then_some(stats)
}

impl Adapter {
    pub fn new(runtime: Runtime, workspace: Workspace) -> Result<Self, AdapterError> {
        let source = match runtime {
            Runtime::ClaudeCode => Source::ClaudeStreamJson,
            Runtime::Codex => Source::CodexJson,
            _ => return Err(AdapterError::Unsupported),
        };
        Ok(Self {
            runtime,
            source,
            workspace,
            session: None,
            sequence: 0,
            calls: BTreeMap::new(),
            terminal: false,
        })
    }

    fn event(&mut self, kind: Kind, received_at: u64) -> Event {
        let session = self.session.as_ref().expect("validated start").clone();
        self.sequence += 1;
        self.terminal = kind == Kind::Ended;
        if kind == Kind::Gap {
            self.calls.clear();
        }
        base_event(self.source, session, kind, self.sequence, received_at)
    }

    fn call_id(&self, id: &Value) -> Result<ResourceId, AdapterError> {
        let session = self.session.as_ref().ok_or(AdapterError::MissingStart)?;
        Ok(self.workspace.resource(&format!(
            "call/v1/{}/{}",
            session.id.as_str(),
            identifier(id)?
        )))
    }

    /// Use only on transport loss after a start. Never invent successful completion.
    pub fn finish(&mut self, received_at: u64) -> Option<Event> {
        if self.session.is_none() || self.terminal {
            return None;
        }
        let event = self.event(Kind::Disconnected, received_at);
        self.terminal = true;
        Some(event)
    }

    /// An unparseable row inside a known stream leaves an explicit gap.
    pub fn ingest(&mut self, line: &[u8], received_at: u64) -> Result<Vec<Event>, AdapterError> {
        let parsed = (line.len() <= MAX_INPUT)
            .then(|| serde_json::from_slice::<Value>(line).ok())
            .flatten();
        match parsed
            .as_ref()
            .ok_or(AdapterError::Invalid)
            .and_then(|v| self.parse(v, received_at))
        {
            Err(AdapterError::Invalid) if self.session.is_some() && !self.terminal => {
                Ok(vec![self.event(Kind::Gap, received_at)])
            }
            other => other,
        }
    }

    fn parse(&mut self, row: &Value, at: u64) -> Result<Vec<Event>, AdapterError> {
        let name = identifier(&row["type"])?;
        let start = match self.source {
            Source::CodexJson if name == "thread.started" => Some(identifier(&row["thread_id"])?),
            Source::ClaudeStreamJson if name == "system" && row["subtype"] == "init" => {
                Some(identifier(&row["session_id"])?)
            }
            _ => None,
        };
        if let Some(id) = start {
            if self.session.is_some() {
                return Err(AdapterError::MixedSessions);
            }
            self.session = Some(Session::new(self.runtime, self.workspace.clone(), id));
            return Ok(vec![self.event(Kind::Started, at)]);
        }
        if name == "system"
            && self.source == Source::ClaudeStreamJson
            && row["subtype"] == "ui_invalidate"
        {
            return Ok(Vec::new());
        }
        let session = self.session.as_ref().ok_or(AdapterError::MissingStart)?;
        let field = if self.runtime == Runtime::ClaudeCode {
            "session_id"
        } else {
            "thread_id"
        };
        if (!row[field].is_null() || self.runtime == Runtime::ClaudeCode)
            && Session::new(
                self.runtime,
                self.workspace.clone(),
                identifier(&row[field])?,
            )
            .id != session.id
        {
            return Err(AdapterError::MixedSessions);
        }
        if self.terminal {
            return Err(AdapterError::MixedSessions);
        }
        match self.source {
            Source::CodexJson => self.codex(name, row, at),
            Source::ClaudeStreamJson => self.claude(name, row, at),
            Source::ClaudeHook => Err(AdapterError::Unsupported),
        }
    }

    fn codex(&mut self, name: &str, row: &Value, at: u64) -> Result<Vec<Event>, AdapterError> {
        let mut event = match name {
            "turn.started" => self.event(Kind::TurnStarted, at),
            "turn.completed" | "turn.failed" => {
                let mut event = self.event(Kind::Ended, at);
                event.outcome = if name == "turn.completed" {
                    Outcome::Succeeded
                } else {
                    Outcome::Failed
                };
                event.usage = usage(row);
                event
            }
            "error" => self.event(Kind::Error, at),
            "item.started" | "item.completed" => {
                let item = &row["item"];
                let ty = identifier(&item["type"])?;
                match ty {
                    "error" => self.event(Kind::Error, at),
                    "agent_message" | "reasoning" | "todo_list" => return Ok(Vec::new()),
                    "command_execution" | "file_change" | "web_search" | "mcp_tool_call"
                    | "collab_tool_call" | "tool_call" => {
                        let id = self.call_id(&item["id"])?;
                        let kind = match (name, ty) {
                            ("item.started", _) => Kind::ToolStarted,
                            (_, "file_change") => Kind::FileChange,
                            _ => Kind::ToolResult,
                        };
                        let mut event = self.event(kind, at);
                        event.tool = Some(tool(ty));
                        event.context = super::context::classify(tool(ty), item);
                        event.invocation_id = Some(id);
                        event.exit_code = item["exit_code"]
                            .as_i64()
                            .and_then(|n| i32::try_from(n).ok());
                        event.duration_ms = number(&item["duration_ms"]);
                        if name == "item.completed" {
                            event.outcome = match (item["status"].as_str(), event.exit_code) {
                                (Some("denied" | "declined"), _) => Outcome::Denied,
                                (Some("failed"), _) => Outcome::Failed,
                                (_, Some(n)) if n != 0 => Outcome::Failed,
                                (Some("completed"), _) | (_, Some(0)) => Outcome::Succeeded,
                                _ => Outcome::Unknown,
                            };
                        }
                        event
                    }
                    _ => self.event(Kind::Gap, at),
                }
            }
            "item.updated" => return Ok(Vec::new()),
            _ => self.event(Kind::Gap, at),
        };
        if event.kind == Kind::Error {
            event.outcome = Outcome::Failed;
        }
        Ok(vec![event])
    }

    fn claude(&mut self, name: &str, row: &Value, at: u64) -> Result<Vec<Event>, AdapterError> {
        match name {
            "result" => {
                let mut event = self.event(Kind::Ended, at);
                event.outcome = match (row["is_error"].as_bool(), row["subtype"].as_str()) {
                    (Some(true), _) => Outcome::Failed,
                    (_, Some(reason)) if reason.starts_with("error_") => Outcome::Failed,
                    (Some(false), Some("success")) => Outcome::Succeeded,
                    _ => Outcome::Unknown,
                };
                event.usage = usage(row);
                event.duration_ms = number(&row["duration_ms"]);
                Ok(vec![event])
            }
            "assistant" | "user" => {
                let blocks = row["message"]["content"]
                    .as_array()
                    .ok_or(AdapterError::Invalid)?;
                if blocks.len() > 128 {
                    return Err(AdapterError::Invalid);
                }
                let mut output = Vec::new();
                for block in blocks {
                    match self.block(block, name, at) {
                        Ok(Some(event)) => output.push(event),
                        Ok(None) => {}
                        Err(_) => output.push(self.event(Kind::Gap, at)),
                    }
                }
                Ok(output)
            }
            "rate_limit_event" | "stream_event" | "system" => Ok(Vec::new()),
            _ => Ok(vec![self.event(Kind::Gap, at)]),
        }
    }

    fn block(&mut self, block: &Value, name: &str, at: u64) -> Result<Option<Event>, AdapterError> {
        match (identifier(&block["type"])?, name) {
            ("tool_use", "assistant") => {
                let id = self.call_id(&block["id"])?;
                let category = tool(identifier(&block["name"])?);
                if self.calls.len() >= MAX_CALLS || self.calls.contains_key(&id) {
                    return Err(AdapterError::Invalid);
                }
                self.calls.insert(id.clone(), category);
                let mut event = self.event(Kind::ToolStarted, at);
                event.tool = Some(category);
                event.context = super::context::classify(category, &block["input"]);
                event.invocation_id = Some(id);
                Ok(Some(event))
            }
            ("tool_result", "user") => {
                let id = self.call_id(&block["tool_use_id"])?;
                let mut event = self.event(Kind::ToolResult, at);
                event.tool = self.calls.remove(&id);
                event.invocation_id = Some(id);
                event.outcome = match block.get("is_error") {
                    Some(Value::Bool(true)) => Outcome::Failed,
                    Some(Value::Bool(false)) | None => Outcome::Succeeded,
                    _ => Outcome::Unknown,
                };
                Ok(Some(event))
            }
            ("text" | "thinking" | "redacted_thinking", _) => Ok(None),
            _ => Err(AdapterError::Invalid),
        }
    }
}

pub(super) fn base_event(
    source: Source,
    session: Session,
    kind: Kind,
    sequence: u64,
    received_at: u64,
) -> Event {
    let source_id = session
        .workspace
        .resource(&format!("source/v1/{}", session.id.as_str()));
    let evidence =
        session
            .workspace
            .resource(&format!("event/v1/{}/{}", source_id.as_str(), sequence));
    Event {
        version: 1,
        source,
        session,
        sequence,
        source_id,
        evidence,
        source_at: None,
        received_at,
        kind,
        outcome: Outcome::Unknown,
        tool: None,
        context: None,
        invocation_id: None,
        exit_code: None,
        duration_ms: None,
        usage: None,
    }
}
