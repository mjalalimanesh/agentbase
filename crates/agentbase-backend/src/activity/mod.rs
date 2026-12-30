//! Passive evidence from one caller-selected structured output stream.
//! This module never launches, enumerates or attaches to a runtime.
mod adapter;
mod context;
mod hook;
pub(crate) mod origin;
pub use hook::{Hook, project_hook};
pub use origin::{Origin, observe_origin};
mod pairing;
pub(crate) use pairing::{Invocations, continues};
mod state;
mod store;
pub use adapter::{Adapter, AdapterError};
pub use context::{Command, Context, Indicator};
pub use state::{SessionState, Status, summarize};
pub use store::{Activity, Consent, Entry, MAX_EVENTS, RETENTION_MS};
mod overview;
pub use overview::{Action, Group, Overview, OverviewRow, overview};
pub(crate) use store::{consent, read};

use crate::model::{ResourceId, Session};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    CodexJson,
    ClaudeStreamJson,
    ClaudeHook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Started,
    TurnStarted,
    ToolStarted,
    ToolResult,
    FileChange,
    Error,
    Idle,
    Waiting,
    PermissionRequest,
    Ended,
    Gap,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Succeeded,
    Failed,
    Denied,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    Shell,
    Read,
    Write,
    Search,
    Network,
    Mcp,
    Agent,
    Other,
}

/// Numeric usage only. Providers may include cached input within total input.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_tokens: Option<u64>,
    pub cost_micros_usd: Option<u64>,
}

/// No free-form payloads. IDs are local fingerprints or monotonically increasing
/// counters. Source and receipt timestamps are milliseconds since Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Event {
    pub version: u8,
    pub source: Source,
    pub source_id: ResourceId,
    pub session: Session,
    pub sequence: u64,
    pub source_at: Option<u64>,
    pub received_at: u64,
    pub kind: Kind,
    pub outcome: Outcome,
    pub tool: Option<Tool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
    pub invocation_id: Option<ResourceId>,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub usage: Option<Usage>,
    pub evidence: ResourceId,
}
