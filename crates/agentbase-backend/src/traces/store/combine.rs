//! Append-only evidence. A previously open span may finish, or gain a
//! monotonic progress marker. Closed observations cannot be rewritten.
use crate::model::ResourceId;
use crate::traces::{MAX_FINDINGS, MAX_LINKS, MAX_SPANS, Outcome, Span, Trace, TraceError};
use std::collections::BTreeMap;

fn append<T: Clone + PartialEq>(
    all: &mut BTreeMap<ResourceId, T>,
    more: &BTreeMap<ResourceId, T>,
) -> Result<(), TraceError> {
    for (id, record) in more {
        if let Some(old) = all.get(id) {
            if old != record {
                return Err(TraceError::Conflict);
            }
        } else {
            all.insert(id.clone(), record.clone());
        }
    }
    Ok(())
}

fn prior_open(old: &Span, new: &Span) -> bool {
    if old.outcome != Outcome::Open
        || old.end_ms.is_some()
        || (new.outcome != Outcome::Open && new.end_ms.is_none())
        || (new.outcome == Outcome::Open && new.last_progress_ms < old.last_progress_ms)
        || new
            .last_progress_ms
            .is_some_and(|n| old.last_progress_ms.is_some_and(|o| n < o))
        || new
            .end_ms
            .is_some_and(|n| old.last_progress_ms.is_some_and(|o| n < o))
    {
        return false;
    }
    let mut candidate = old.clone();
    candidate.end_ms = new.end_ms;
    candidate.outcome = new.outcome;
    candidate.last_progress_ms = new.last_progress_ms;
    if candidate.measurements.is_empty() {
        candidate.measurements.clone_from(&new.measurements);
    }
    if candidate.used.is_none() {
        candidate.used.clone_from(&new.used);
    }
    candidate == *new
}

pub(super) fn combine(old: &Trace, batch: &Trace) -> Result<Trace, TraceError> {
    if old.id != batch.id || old.project != batch.project || old.version != batch.version {
        return Err(TraceError::Scope);
    }
    let mut merged = old.clone();
    for (id, span) in &batch.spans {
        if let Some(previous) = old.spans.get(id) {
            let mut updated = span.clone();
            updated.last_progress_ms = updated.last_progress_ms.or(previous.last_progress_ms);
            if previous == &updated || prior_open(span, previous) {
                continue;
            }
            if !prior_open(previous, &updated) {
                return Err(TraceError::Conflict);
            }
            merged.spans.insert(id.clone(), updated);
        } else {
            merged.spans.insert(id.clone(), span.clone());
        }
    }
    append(&mut merged.links, &batch.links)?;
    append(&mut merged.findings, &batch.findings)?;
    merged.observed_through_ms = old.observed_through_ms.max(batch.observed_through_ms);
    if merged.spans.len() > MAX_SPANS
        || merged.links.len() > MAX_LINKS
        || merged.findings.len() > MAX_FINDINGS
    {
        return Err(TraceError::Limit);
    }
    Ok(merged)
}
