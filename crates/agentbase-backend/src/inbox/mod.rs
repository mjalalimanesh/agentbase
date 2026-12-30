//! Workspace inbox derived from retained metadata and a separate current health scan.
//! No prompt, command, tool arguments, destinations or arbitrary messages enter this module.
mod collect;
mod preferences;
mod rules;
mod store;
pub use preferences::{Preferences, Quiet};
pub use store::{Change, Decision, Digest, Duration, Review, State, notices, overview};

use crate::{
    activity::{Command, Entry, Indicator, Kind, Outcome, Source, Tool},
    health::{Check, Family, Issue, Severity},
    model::{ResourceId, RevisionId, SessionId, Workspace},
    registry::Runtime,
};
use serde::Serialize;
use std::collections::BTreeSet;

pub const MAX_GROUPS: usize = 384;
const EXAMPLES: usize = 5;
const PER_CATEGORY: usize = 20;
const NOTICES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Security,
    Failure,
    Blocked,
    Milestone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    Configuration,
    AccessExpansion,
    HookChange,
    SensitiveFile,
    CredentialInput,
    PrivilegeRequest,
    PermissionChange,
    RecursiveRemoval,
    PolicyWrite,
    UnrestrictedCommand,
    McpConcern,
    PossibleInjection,
    PossibleBypass,
    PossibleExposure,
    Denied,
    Waiting,
    Interrupted,
    Failure,
    Completed,
}

impl Rule {
    fn category(self) -> Category {
        match self {
            Self::Denied | Self::Waiting | Self::Interrupted => Category::Blocked,
            Self::Failure => Category::Failure,
            Self::Completed => Category::Milestone,
            _ => Category::Security,
        }
    }
    fn rating(self, issue: Option<&Issue>) -> (Severity, Confidence, bool) {
        use Rule::*;
        use Severity::*;
        match self {
            Configuration => {
                let f = issue.expect("configuration evidence");
                (
                    f.severity,
                    if f.hypothesis {
                        Confidence::Low
                    } else {
                        Confidence::High
                    },
                    f.hypothesis,
                )
            }
            AccessExpansion => (Medium, Confidence::Medium, false),
            HookChange => (Medium, Confidence::High, false),
            CredentialInput | PrivilegeRequest | RecursiveRemoval => {
                (High, Confidence::Medium, true)
            }
            SensitiveFile | PermissionChange | PolicyWrite => (Medium, Confidence::Medium, true),
            UnrestrictedCommand | McpConcern => (Medium, Confidence::Low, true),
            PossibleInjection | PossibleBypass => (Medium, Confidence::Low, true),
            PossibleExposure => (High, Confidence::Low, true),
            Failure | Waiting | Denied => (Medium, Confidence::High, false),
            Interrupted => (Medium, Confidence::Medium, false),
            Completed => (Low, Confidence::High, false),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    pub id: i64,
    pub sequence: u64,
    pub evidence: ResourceId,
    pub received_at: u64,
    pub source: Source,
    pub kind: Kind,
    pub outcome: Outcome,
    pub tool: Option<Tool>,
    pub command: Option<Command>,
    pub indicators: BTreeSet<Indicator>,
    pub snapshot_id: Option<i64>,
    pub snapshot_at: Option<u64>,
    pub conflict: bool,
}
impl From<&Entry> for Citation {
    fn from(value: &Entry) -> Self {
        let e = &value.event;
        Self {
            id: value.id,
            sequence: e.sequence,
            evidence: e.evidence.clone(),
            received_at: e.received_at,
            source: e.source,
            kind: e.kind,
            outcome: e.outcome,
            tool: e.tool,
            command: e.context.as_ref().and_then(|c| c.command),
            indicators: e
                .context
                .as_ref()
                .map(|c| c.indicators.clone())
                .unwrap_or_default(),
            snapshot_id: value.snapshot_id,
            snapshot_at: value.snapshot_at,
            conflict: value.conflict,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    pub event: Citation,
    pub related: Option<Citation>,
    pub result: Option<Citation>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: ResourceId,
    pub stamp: RevisionId,
    pub category: Category,
    pub rule: Rule,
    pub severity: Severity,
    pub confidence: Confidence,
    pub experimental: bool,
    pub runtime: Option<Runtime>,
    pub session: Option<SessionId>,
    pub tool: Option<Tool>,
    pub snapshot_id: Option<i64>,
    pub issue: Option<Issue>,
    pub history: Option<crate::history::SnapshotChange>,
    pub first_at: u64,
    pub latest_at: u64,
    pub count: usize,
    pub examples: Vec<Occurrence>,
    pub review: Review,
    pub notify: bool,
    #[serde(skip)]
    revision: RevisionId,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub total: usize,
    pub open: usize,
    pub high: usize,
    pub security: usize,
    pub failed: usize,
    pub blocked: usize,
    pub milestones: usize,
    pub notifications: usize,
    pub omitted: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub workspace: Workspace,
    pub observed_at: u64,
    pub enabled: bool,
    pub checked_at: Option<u64>,
    pub incomplete: bool,
    pub missing_snapshots: usize,
    pub incomplete_snapshots: usize,
    pub history_coverage: crate::history::HistoryCoverage,
    pub gaps: usize,
    pub groups: Vec<Group>,
    pub summary: Summary,
    pub preferences: Preferences,
    pub preference_stamp: RevisionId,
}
