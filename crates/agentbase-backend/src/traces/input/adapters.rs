use super::{Ids, MAX_COUNTER, MAX_TIME};
use crate::model::ResourceId;
use crate::traces::*;
use serde_json::Value;
use std::collections::BTreeSet;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

type Namespace = (Format, ResourceId);

fn text(value: &Value) -> Result<&str, TraceError> {
    value.as_str().ok_or(TraceError::Source)
}

fn timestamp(format: Format, value: &Value, gaps: &mut BTreeSet<SourceGap>) -> Option<u64> {
    if value.is_null() {
        return None;
    }
    let ms = match format {
        Format::Agentbase => value.as_u64(),
        Format::Otlp => value
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0)
            .map(|n| n / 1_000_000),
        Format::AgentsSdk | Format::LangSmith => {
            let s = value.as_str().unwrap_or("");
            if s.len() >= 19
                && !s.ends_with(['z', 'Z'])
                && !s.get(10..).is_some_and(|s| s.contains(['+', '-']))
            {
                gaps.insert(SourceGap::UnzonedTime);
                return None;
            }
            OffsetDateTime::parse(s, &Rfc3339)
                .ok()
                .and_then(|dt| u64::try_from(dt.unix_timestamp_nanos().div_euclid(1_000_000)).ok())
        }
    };
    let ms = ms.filter(|n| *n <= MAX_TIME);
    if ms.is_none() {
        gaps.insert(SourceGap::InvalidTime);
    }
    ms
}

// Preserve only selected scalar OTel attributes. Do not inspect the span
// name, logs, caller-provided tool arguments or model I/O.
fn attribute<'a>(row: &'a Value, key: &str) -> Option<&'a Value> {
    let mut matches = row["attributes"]
        .as_array()?
        .iter()
        .filter(|a| a["key"] == key);
    let v = matches.next()?;
    matches.next().is_none().then_some(&v["value"])
}

fn classify(format: Format, row: &Value) -> (Role, Outcome) {
    use Outcome::*;
    use Role::*;
    match format {
        Format::Agentbase => (
            serde_json::from_value(row["role"].clone()).unwrap_or(Other),
            serde_json::from_value(row["outcome"].clone()).unwrap_or(Unknown),
        ),
        Format::AgentsSdk => {
            let role = match row["span_data"]["type"].as_str() {
                Some("agent") => Agent,
                Some("generation" | "response") => Model,
                Some("handoff") => Handoff,
                Some("function") => Tool,
                Some("guardrail") => Check,
                _ => Other,
            };
            let status = if !row["error"].is_null() {
                Failed
            } else if row.get("error").is_some() && !row["ended_at"].is_null() {
                Finished
            } else {
                Unknown
            };
            (role, status)
        }
        Format::LangSmith => {
            let role = match row["run_type"].as_str() {
                Some("chain") => Workflow,
                Some("llm") => Model,
                Some("tool" | "retriever") => Tool,
                _ => Other,
            };
            let status = if !row["error"].is_null() {
                Failed
            } else {
                match row["status"].as_str() {
                    Some("success") => Succeeded,
                    Some("pending") => Open,
                    Some("error") => Failed,
                    Some("cancelled" | "interrupted") => Interrupted,
                    _ => Unknown,
                }
            };
            (role, status)
        }
        Format::Otlp => {
            let kind =
                attribute(row, "gen_ai.operation.name").and_then(|v| v["stringValue"].as_str());
            let role = match kind {
                Some("invoke_agent") => Agent,
                Some("invoke_workflow") => Workflow,
                Some("execute_tool") => Tool,
                Some("chat" | "text_completion" | "generate_content") => Model,
                _ => Other,
            };
            let status = match row["status"]["code"].as_u64() {
                Some(1) => Succeeded,
                Some(2) => Failed,
                _ => Unknown,
            };
            (role, status)
        }
    }
}

fn tokens(format: Format, row: &Value, role: Role) -> Option<Result<u64, ()>> {
    let pair = |input: Option<u64>, output: Option<u64>| {
        input
            .zip(output)
            .and_then(|(a, b)| a.checked_add(b))
            .ok_or(())
    };
    let result = match format {
        Format::AgentsSdk if role == Role::Model && !row["span_data"]["usage"].is_null() => {
            let u = &row["span_data"]["usage"];
            pair(u["input_tokens"].as_u64(), u["output_tokens"].as_u64())
        }
        Format::LangSmith if !row["total_tokens"].is_null() => {
            row["total_tokens"].as_u64().ok_or(())
        }
        Format::Otlp if role == Role::Model => {
            let count =
                |k: &str| attribute(row, k).and_then(|v| v["intValue"].as_str()?.parse().ok());
            let (a, b) = (
                count("gen_ai.usage.input_tokens"),
                count("gen_ai.usage.output_tokens"),
            );
            if a.is_none() && b.is_none() {
                return None;
            }
            pair(a, b)
        }
        _ => return None,
    };
    Some(result.and_then(|n| if n <= MAX_COUNTER { Ok(n) } else { Err(()) }))
}

pub(super) fn read(
    ids: &Ids<'_>,
    source: &Namespace,
    row: &Value,
) -> Result<(Span, Vec<Link>), TraceError> {
    let format = source.0;
    let (id_key, trace_key, parent_key, start_key, end_key) = match format {
        Format::Agentbase => ("id", "traceId", "parentId", "startMs", "endMs"),
        Format::AgentsSdk => {
            if row["object"] != "trace.span" || !row["span_data"].is_object() {
                return Err(TraceError::Source);
            }
            ("id", "trace_id", "parent_id", "started_at", "ended_at")
        }
        Format::LangSmith => ("id", "trace_id", "parent_run_id", "start_time", "end_time"),
        Format::Otlp => (
            "spanId",
            "traceId",
            "parentSpanId",
            "startTimeUnixNano",
            "endTimeUnixNano",
        ),
    };
    if (format != Format::Agentbase || row.get(trace_key).is_some())
        && ids.source(format, text(&row[trace_key])?)? != source.1
    {
        return Err(TraceError::Reference);
    }
    let id = ids.span(source, text(&row[id_key])?)?;
    let mut gaps = BTreeSet::new();
    let parent = match row.get(parent_key) {
        Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() && format == Format::Otlp => None,
        Some(raw) => Some(ids.span(source, text(raw)?)?),
        None => {
            if format != Format::Otlp {
                gaps.insert(SourceGap::MissingParent);
            }
            None
        }
    };
    let start_ms = timestamp(format, &row[start_key], &mut gaps);
    let end_ms = timestamp(format, &row[end_key], &mut gaps);
    let (role, mut outcome) = classify(format, row);
    if start_ms.is_none() {
        gaps.insert(SourceGap::MissingStart);
    }
    if outcome == Outcome::Open && end_ms.is_some() {
        outcome = Outcome::Unknown;
    }
    if outcome != Outcome::Open && end_ms.is_none() {
        gaps.insert(SourceGap::MissingEnd);
    }
    if role == Role::Other {
        gaps.insert(SourceGap::UnknownKind);
    }
    if outcome == Outcome::Unknown {
        gaps.insert(SourceGap::UnknownOutcome);
    }
    let mut measurements = vec![];
    match tokens(format, row, role) {
        Some(Ok(n)) => measurements.push(Measurement {
            id: ids.scoped("native-measurement", id.as_str()),
            scope: Scope::Inclusive,
            values: Metrics {
                tokens: Some(n),
                ..Metrics::default()
            },
        }),
        Some(Err(_)) => {
            gaps.insert(SourceGap::InvalidMeasurement);
        }
        None => {}
    }
    let mut links = Vec::new();
    if format == Format::Otlp {
        if row["droppedLinksCount"].as_u64().unwrap_or(0) > 0 {
            gaps.insert(SourceGap::DroppedLinks);
        }
        if let Some(values) = row.get("links") {
            let values = values.as_array().ok_or(TraceError::Source)?;
            if values.len() > 32 {
                return Err(TraceError::Limit);
            }
            for raw in values {
                let trace = ids.source(format, text(&raw["traceId"])?)?;
                let from = ids.span(&(format, trace), text(&raw["spanId"])?)?;
                links.push(Link {
                    id: ids.scoped("otel-link", &format!("{}/{}", from.as_str(), id.as_str())),
                    kind: LinkKind::Reference,
                    basis: Basis::Native,
                    from,
                    to: Some(id.clone()),
                    via: None,
                    expected_grants: None,
                    planned: false,
                    wait_ms: None,
                });
            }
        }
    }
    let span = Span {
        id,
        source_trace: source.1.clone(),
        parent,
        format,
        role,
        runtime: None,
        stage: None,
        start_ms,
        end_ms,
        outcome,
        gaps,
        task: None,
        attempt: None,
        attempt_id: None,
        operation: None,
        call: None,
        tool: None,
        grants: None,
        used: None,
        budget_ms: None,
        last_progress_ms: None,
        measurements,
    };
    Ok((span, links))
}
