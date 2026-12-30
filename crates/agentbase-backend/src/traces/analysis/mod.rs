//! Retrospective analysis only. A supplied source watermark bounds any claim
//! of a possible stall. Host time and import time are never liveness evidence.
mod metrics;
mod patterns;
mod timing;
use super::{Graph, LinkKind, LinkState, Role};
use crate::activity::Tool;
use crate::model::ResourceId;
pub use metrics::{Charges, Total};
pub use patterns::{Pattern, PatternKind};
use serde::Serialize;
use std::collections::BTreeMap;
pub use timing::{SpanTime, Timing, Uncovered};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub timing: Timing,
    pub charges: Charges,
    pub tools: ToolCounts,
    pub patterns: Vec<Pattern>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCounts {
    pub total: usize,
    pub by_tool: BTreeMap<Tool, usize>,
    pub repeated_ids: usize,
    pub partial: bool,
}

pub fn analyze(graph: &Graph) -> Analysis {
    let partial = !graph.gaps.is_empty()
        || graph
            .relationships
            .iter()
            .any(|e| e.state == LinkState::Unresolved || e.timing_mismatch)
        || graph
            .spans
            .iter()
            .any(|s| !s.gaps.is_empty() || s.end_ms.is_none());
    let timing = timing::compute(graph, partial);
    let patterns = patterns::detect(graph, timing.elapsed_ms);
    let charges = metrics::compute(graph, partial);
    let tools = counts(graph, partial);
    Analysis {
        timing,
        charges,
        tools,
        patterns,
    }
}

fn counts(graph: &Graph, mut partial: bool) -> ToolCounts {
    let mut calls = BTreeMap::<&ResourceId, Tool>::new();
    let mut repeated_ids = 0;
    for s in graph.spans.iter().filter(|s| s.role == Role::Tool) {
        let key = s.call.as_ref().unwrap_or(&s.id);
        let category = s.tool.unwrap_or(Tool::Other);
        if let Some(previous) = calls.get_mut(key) {
            repeated_ids += 1;
            if *previous != category {
                *previous = Tool::Other;
                partial = true;
            }
        } else {
            calls.insert(key, category);
        }
    }
    let mut by_tool = BTreeMap::new();
    for &category in calls.values() {
        *by_tool.entry(category).or_default() += 1;
    }
    ToolCounts {
        total: calls.len(),
        by_tool,
        repeated_ids,
        partial,
    }
}

fn parents(graph: &Graph) -> BTreeMap<&ResourceId, &ResourceId> {
    graph
        .relationships
        .iter()
        .filter(|e| e.carries_work() && e.link.kind == LinkKind::Parent)
        .filter_map(|e| Some((e.link.to.as_ref()?, &e.link.from)))
        .collect()
}
