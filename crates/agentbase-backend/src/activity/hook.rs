//! One provider hook per delivery. No callback decisions or free text cross this boundary.
use super::adapter::{base_event, identifier, number, tool};
use super::{AdapterError, Context, Event, Kind, Outcome, Source, Tool};
use crate::local::Project;
use crate::model::{ResourceId, Session};
use serde_json::Value;

pub struct Hook {
    pub(super) session: Session,
    kind: Kind,
    outcome: Outcome,
    tool: Option<Tool>,
    invocation_id: Option<ResourceId>,
    context: Option<Context>,
    duration_ms: Option<u64>,
}

impl Hook {
    pub fn is_start(&self) -> bool {
        self.kind == Kind::Started
    }

    pub(super) fn event(self, sequence: u64, at: u64) -> Event {
        Event {
            outcome: self.outcome,
            tool: self.tool,
            invocation_id: self.invocation_id,
            context: self.context,
            duration_ms: self.duration_ms,
            ..base_event(Source::ClaudeHook, self.session, self.kind, sequence, at)
        }
    }
}

pub fn project_hook(project: &Project, bytes: &[u8]) -> Result<Option<Hook>, AdapterError> {
    if bytes.len() > 1024 * 1024 {
        return Err(AdapterError::Invalid);
    }
    let row: Value = serde_json::from_slice(bytes).map_err(|_| AdapterError::Invalid)?;
    // Do not use the payload to select a project or follow any transcript paths.
    if row["cwd"].as_str() != project.root.to_str() || !row["cwd"].is_string() {
        return Err(AdapterError::Invalid);
    }
    let name = identifier(&row["hook_event_name"])?;
    let agent = row.get("agent_id").map(identifier).transpose()?;
    let session = Session::claude_hook(
        project.workspace.clone(),
        identifier(&row["session_id"])?,
        agent,
    );
    let kind = match name {
        "SessionStart" | "SessionEnd" | "UserPromptSubmit" if agent.is_some() => {
            return Err(AdapterError::Invalid);
        }
        "SubagentStart" | "SubagentStop" if agent.is_none() => return Err(AdapterError::Invalid),
        "SessionStart" | "SubagentStart" => Kind::Started,
        "UserPromptSubmit" => Kind::TurnStarted,
        "SubagentStop" | "SessionEnd" => Kind::Ended,
        "StopFailure" => Kind::Error,
        "Notification" => match identifier(&row["notification_type"])? {
            "idle_prompt" => Kind::Idle,
            "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" => Kind::Waiting,
            _ => return Ok(None),
        },
        "PermissionRequest" => Kind::PermissionRequest,
        "PreToolUse" => Kind::ToolStarted,
        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => Kind::ToolResult,
        _ => return Ok(None),
    };
    let outcome = match name {
        "PermissionDenied" => Outcome::Denied,
        "PostToolUseFailure" | "StopFailure" => Outcome::Failed,
        "PostToolUse" => Outcome::Succeeded,
        // A hook at session or subagent exit cannot establish task success.
        _ => Outcome::Unknown,
    };
    let mut hook = Hook {
        session,
        kind,
        outcome,
        tool: None,
        invocation_id: None,
        context: None,
        duration_ms: None,
    };
    if kind == Kind::PermissionRequest {
        // A request has no invocation ID and proves neither a decision nor
        // an attempt. Ignore inputs, permission suggestions and MCP details.
        hook.tool = Some(tool(identifier(&row["tool_name"])?));
    } else if matches!(kind, Kind::ToolStarted | Kind::ToolResult) {
        let category = tool(identifier(&row["tool_name"])?);
        hook.tool = Some(category);
        hook.invocation_id = Some(project.workspace.resource(&format!(
            "call/v1/{}/{}",
            hook.session.id.as_str(),
            identifier(&row["tool_use_id"])?,
        )));
        hook.context = super::context::classify(category, &row["tool_input"]);
        if matches!(name, "PostToolUse" | "PostToolUseFailure") {
            hook.duration_ms = number(&row["duration_ms"]);
        }
    }
    Ok(Some(hook))
}
