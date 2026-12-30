//! Explicit, file-based observations of work outside AgentBase. The wire
//! adapters discard names and bodies before constructing any durable types.
mod analysis;
mod audit;
pub use audit::audit;
mod graph;
pub use analysis::{
    Analysis, Charges, Pattern, PatternKind, SpanTime, Timing, ToolCounts, Total, Uncovered,
    analyze,
};
mod input;
mod model;
mod security;
mod store;
pub use graph::{Gap, Graph, LinkState, Reason, Relationship, assemble};
pub use input::project;
pub use model::*;
pub use security::{Incident, Risk, Security, Transfer, assess};
pub use store::{Change, Detail, Import, Index, MAX_TRACES, Preview, Report, Summary};

pub const MAX_SPANS: usize = 192;
pub const MAX_LINKS: usize = 512;
pub const MAX_FINDINGS: usize = 96;
pub const MAX_BYTES: usize = 384 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TraceError {
    #[error("Use a single JSON document with unique property names")]
    Document,
    #[error("Unsupported trace format. Use version 1")]
    Version,
    #[error("Unsupported source or malformed trace record")]
    Source,
    #[error("Check trace, span, task and source identifiers")]
    Identifier,
    #[error("Use distinct source aliases and a single consistent record per identifier")]
    Ambiguous,
    #[error("A trace reference has an unknown source or invalid shape")]
    Reference,
    #[error("Invalid or conflicting span details")]
    Details,
    #[error("Use nonnegative, bounded integer counters and timestamps")]
    Number,
    #[error("Trace exceeds the import or retention limit")]
    Limit,
    #[error("This operation requires the selected project")]
    Scope,
    #[error("The reviewed trace has changed. Review the import again")]
    Stale,
    #[error("Existing evidence conflicts with this import")]
    Conflict,
    #[error("Trace unavailable in this project")]
    Missing,
    #[error("Review the input privacy notice before inspecting a trace")]
    Consent,
    #[error("Select one, seven or thirty days of retention")]
    Retention,
    #[error("Trace storage is unavailable")]
    Storage,
}
