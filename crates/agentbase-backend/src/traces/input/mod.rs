//! Import a bounded, explicitly selected JSON envelope. Do not persist the
//! envelope or any raw input. Ignore additive fields at the adapter boundary.
mod adapters;
mod id;

use super::*;
use crate::activity::Tool;
use crate::model::{ResourceId, Workspace};
use crate::registry::Runtime;
use id::{Ids, key};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_TIME: u64 = 253_402_300_799_999;
const MAX_COUNTER: u64 = 10_000_000_000_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    trace_id: String,
    observed_through_ms: Option<u64>,
    sources: Vec<Source>,
    #[serde(default)]
    details: Vec<Details>,
    #[serde(default)]
    links: Vec<WireLink>,
    #[serde(default)]
    findings: Vec<WireFinding>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    id: String,
    format: Format,
    trace_id: String,
    #[serde(default)]
    spans: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    span: String,
    task_id: Option<String>,
    attempt: Option<u32>,
    runtime: Option<Runtime>,
    stage: Option<Stage>,
    tool: Option<Tool>,
    operation_id: Option<String>,
    call_id: Option<String>,
    grants: Option<BTreeSet<Capability>>,
    used: Option<BTreeSet<Capability>>,
    budget_ms: Option<u64>,
    last_progress_ms: Option<u64>,
    measurement: Option<WireMeasurement>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireMeasurement {
    id: String,
    scope: Scope,
    tokens: Option<u64>,
    cpu_ms: Option<u64>,
    cost_micros_usd: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireLink {
    id: String,
    kind: LinkKind,
    from: String,
    // Require an explicit null for a known but uninstrumented endpoint.
    to: Value,
    via: Option<String>,
    #[serde(default)]
    proposed: bool,
    expected_grants: Option<BTreeSet<Capability>>,
    #[serde(default)]
    planned: bool,
    wait_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireFinding {
    id: String,
    span: String,
    source: String,
    signal: Signal,
    severity: Severity,
    at_ms: Option<u64>,
}

fn bounded(value: Option<u64>, max: u64) -> Result<Option<u64>, TraceError> {
    if value.is_some_and(|v| v > max) {
        return Err(TraceError::Number);
    }
    Ok(value)
}

fn merge<T: PartialEq>(
    map: &mut BTreeMap<ResourceId, T>,
    id: &ResourceId,
    value: T,
) -> Result<(), TraceError> {
    if map.get(id).is_some_and(|previous| previous != &value) {
        return Err(TraceError::Ambiguous);
    }
    map.insert(id.clone(), value);
    Ok(())
}

pub fn project(workspace: &Workspace, document: &str) -> Result<Trace, TraceError> {
    if document.len() > MAX_BYTES {
        return Err(TraceError::Limit);
    }
    crate::json_file::object(document).map_err(|_| TraceError::Document)?;
    let raw: Value = serde_json::from_str(document).map_err(|_| TraceError::Document)?;
    if raw["version"] != 1 {
        return Err(TraceError::Version);
    }
    let input: Envelope = serde_json::from_value(raw).map_err(|_| TraceError::Source)?;
    if input.sources.is_empty()
        || input.sources.len() > 24
        || input.details.len() > MAX_SPANS
        || input.sources.iter().map(|s| s.spans.len()).sum::<usize>() > MAX_SPANS
        || input.links.len() > MAX_LINKS
        || input.findings.len() > MAX_FINDINGS
    {
        return Err(TraceError::Limit);
    }
    let mut ids = Ids::new(workspace, &input.trace_id)?;
    let mut trace = Trace {
        version: 1,
        project: workspace.resource("traces/project/v1"),
        observed_through_ms: bounded(input.observed_through_ms, MAX_TIME)?,
        id: ids.trace.clone(),
        spans: BTreeMap::new(),
        links: BTreeMap::new(),
        findings: BTreeMap::new(),
    };
    for source in input.sources {
        let scope = (source.format, ids.source(source.format, &source.trace_id)?);
        if ids
            .aliases
            .insert(key(&source.id)?.to_owned(), scope.clone())
            .is_some()
        {
            return Err(TraceError::Ambiguous);
        }
        for row in source.spans {
            let (span, links) = adapters::read(&ids, &scope, &row)?;
            for link in links {
                merge(&mut trace.links, &link.id.clone(), link)?;
            }
            merge(&mut trace.spans, &span.id.clone(), span)?;
        }
    }
    let mut seen = BTreeSet::new();
    for detail in input.details {
        let id = ids.reference(&detail.span)?;
        if !seen.insert(id.clone()) {
            return Err(TraceError::Ambiguous);
        }
        let span = trace.spans.get_mut(&id).ok_or(TraceError::Reference)?;
        detail.attach(&ids, span)?;
    }
    for raw in input.links {
        let link = raw.project(&ids)?;
        merge(&mut trace.links, &link.id.clone(), link)?;
    }
    for raw in input.findings {
        let source = ids.identified("finding-source", &raw.source)?;
        let id = ids.scoped("finding", &format!("{}/{}", source.as_str(), key(&raw.id)?));
        let finding = Finding {
            id: id.clone(),
            source,
            span: ids.reference(&raw.span)?,
            signal: raw.signal,
            severity: raw.severity,
            at_ms: bounded(raw.at_ms, MAX_TIME)?,
        };
        merge(&mut trace.findings, &id, finding)?;
    }
    if trace.links.len() > MAX_LINKS {
        return Err(TraceError::Limit);
    }
    if trace.spans.is_empty() && trace.findings.is_empty() && trace.links.is_empty() {
        return Err(TraceError::Source);
    }
    Ok(trace)
}

impl Details {
    fn attach(self, ids: &Ids<'_>, span: &mut Span) -> Result<(), TraceError> {
        if (self.attempt.is_some() && self.task_id.is_none())
            || self.attempt == Some(0)
            || self.budget_ms == Some(0)
            || (span.role != Role::Tool
                && (self.tool.is_some() || self.operation_id.is_some() || self.call_id.is_some()))
        {
            return Err(TraceError::Details);
        }
        span.task = self
            .task_id
            .map(|s| ids.identified("task", &s))
            .transpose()?;
        span.attempt = self.attempt;
        span.attempt_id =
            span.task.as_ref().zip(span.attempt).map(|(task, attempt)| {
                ids.scoped("attempt", &format!("{}/{attempt}", task.as_str()))
            });
        span.runtime = self.runtime;
        span.stage = self.stage;
        span.tool = self.tool;
        span.operation = self
            .operation_id
            .map(|s| ids.identified("operation", &s))
            .transpose()?;
        span.call = self
            .call_id
            .map(|s| ids.identified("call", &s))
            .transpose()?;
        span.grants = self.grants;
        span.used = self.used;
        span.budget_ms = bounded(self.budget_ms, MAX_COUNTER)?;
        span.last_progress_ms = bounded(self.last_progress_ms, MAX_TIME)?;
        if let Some(raw) = self.measurement {
            let values = Metrics {
                tokens: bounded(raw.tokens, MAX_COUNTER)?,
                cpu_ms: bounded(raw.cpu_ms, MAX_COUNTER)?,
                cost_micros_usd: bounded(raw.cost_micros_usd, MAX_COUNTER)?,
            };
            if values == Metrics::default() {
                return Err(TraceError::Details);
            }
            // A declared measurement replaces native estimates in full. Do
            // not charge the same token report once per representation.
            span.measurements = vec![Measurement {
                id: ids.identified("measurement", &raw.id)?,
                scope: raw.scope,
                values,
            }];
        }
        Ok(())
    }
}

impl WireLink {
    fn project(self, ids: &Ids<'_>) -> Result<Link, TraceError> {
        let transfer = matches!(self.kind, LinkKind::Delegation | LinkKind::Handoff);
        if self.kind == LinkKind::Parent
            || (self.planned && self.kind != LinkKind::Retry)
            || (!transfer && self.expected_grants.is_some())
        {
            return Err(TraceError::Details);
        }
        let to = match self.to {
            Value::Null => None,
            Value::String(s) => Some(ids.reference(&s)?),
            _ => return Err(TraceError::Reference),
        };
        Ok(Link {
            id: ids.identified("link", &self.id)?,
            kind: self.kind,
            from: ids.reference(&self.from)?,
            to,
            via: self.via.map(|s| ids.reference(&s)).transpose()?,
            basis: if self.proposed {
                Basis::Proposed
            } else {
                Basis::Instrumented
            },
            expected_grants: self.expected_grants,
            planned: self.planned,
            wait_ms: bounded(self.wait_ms, MAX_COUNTER)?,
        })
    }
}
