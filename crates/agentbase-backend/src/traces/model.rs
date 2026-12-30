//! V1 storage types contain only typed categories, counters and scoped IDs.
//! No source labels, message bodies, error strings or attributes are retained.
use crate::activity::Tool;
use crate::model::ResourceId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

macro_rules! category {
    ($name:ident { $($value:ident),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { $($value),* }
    };
}

category!(Format {
    Agentbase,
    AgentsSdk,
    LangSmith,
    Otlp
});
category!(Role {
    Agent,
    Workflow,
    Model,
    Tool,
    Handoff,
    Message,
    Check,
    Other
});
category!(Stage {
    Planning,
    Research,
    Implementation,
    Build,
    Test,
    Review,
    Release,
    Recovery,
    DataAccess,
    Verification
});
category!(Outcome {
    Open,
    Finished,
    Succeeded,
    Failed,
    Interrupted,
    Unknown
});
category!(LinkKind {
    Parent,
    Delegation,
    Handoff,
    Dependency,
    Retry,
    Message,
    Reference
});
category!(Basis {
    Native,
    Instrumented,
    Proposed
});
category!(Capability {
    ReadProject,
    WriteProject,
    OutsideProject,
    Shell,
    Network,
    Secrets,
    Delegate,
    Admin,
});
category!(Severity { Low, Medium, High });
category!(Signal {
    PolicyViolation,
    SensitiveAccess,
    PermissionChange,
    SuspiciousTransfer,
    UntrustedInput
});
category!(Scope { Direct, Inclusive });
category!(SourceGap {
    MissingStart,
    UnzonedTime,
    InvalidTime,
    MissingEnd,
    UnknownKind,
    MissingParent,
    UnknownOutcome,
    DroppedLinks,
    InvalidMeasurement
});

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metrics {
    pub tokens: Option<u64>,
    pub cpu_ms: Option<u64>,
    pub cost_micros_usd: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Measurement {
    pub id: ResourceId,
    pub scope: Scope,
    pub values: Metrics,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Span {
    pub id: ResourceId,
    pub format: Format,
    pub source_trace: ResourceId,
    pub parent: Option<ResourceId>,
    pub role: Role,
    pub stage: Option<Stage>,
    pub runtime: Option<crate::registry::Runtime>,
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
    pub outcome: Outcome,
    pub gaps: BTreeSet<SourceGap>,
    pub task: Option<ResourceId>,
    pub attempt: Option<u32>,
    pub attempt_id: Option<ResourceId>,
    pub tool: Option<Tool>,
    /// A caller-supplied equivalence key, never a digest of tool arguments.
    pub operation: Option<ResourceId>,
    pub call: Option<ResourceId>,
    pub grants: Option<BTreeSet<Capability>>,
    pub used: Option<BTreeSet<Capability>>,
    pub budget_ms: Option<u64>,
    pub last_progress_ms: Option<u64>,
    pub measurements: Vec<Measurement>,
}

impl Span {
    pub fn duration(&self) -> Option<u64> {
        self.end_ms?.checked_sub(self.start_ms?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    pub id: ResourceId,
    pub kind: LinkKind,
    pub basis: Basis,
    pub from: ResourceId,
    pub to: Option<ResourceId>,
    pub via: Option<ResourceId>,
    pub expected_grants: Option<BTreeSet<Capability>>,
    pub planned: bool,
    pub wait_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Finding {
    pub id: ResourceId,
    pub span: ResourceId,
    pub source: ResourceId,
    pub signal: Signal,
    pub severity: Severity,
    pub at_ms: Option<u64>,
}

/// Spans, edges and findings use separate identity domains. Ordered maps make
/// replay comparisons independent of the order in a batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trace {
    pub version: u8,
    pub project: ResourceId,
    pub observed_through_ms: Option<u64>,
    pub id: ResourceId,
    pub spans: BTreeMap<ResourceId, Span>,
    pub links: BTreeMap<ResourceId, Link>,
    pub findings: BTreeMap<ResourceId, Finding>,
}
