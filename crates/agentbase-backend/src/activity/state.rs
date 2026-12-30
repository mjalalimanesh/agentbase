use super::{Event, Kind, Origin, Outcome, Source};
use crate::model::Session;
use serde::Serialize;
use std::collections::BTreeMap;

pub const SILENCE_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Running,
    Waiting,
    Idle,
    Completed,
    Failed,
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionState {
    pub session: Session,
    pub source: Source,
    pub origin: Option<Origin>,
    pub has_start: bool,
    pub status: Status,
    pub last_at: u64,
    pub events: usize,
    pub gaps: u64,
    pub failed_tools: usize,
    pub errors: usize,
    pub stale: bool,
    pub disconnected: bool,
    pub conflict: bool,
}

/// Replaying evidence never extends the lifetime of a running session. Order by
/// source sequence, using the first receipt for an identical event.
pub fn summarize<'a>(
    events: impl IntoIterator<Item = &'a Event>,
    now: u64,
) -> Option<SessionState> {
    let mut ordered = BTreeMap::<u64, &Event>::new();
    let mut conflict = false;
    for e in events {
        if let Some(prior) = ordered.get(&e.sequence) {
            let mut incoming = e.clone();
            incoming.received_at = prior.received_at;
            conflict |= incoming != **prior;
            if prior.received_at <= e.received_at {
                continue;
            }
        }
        ordered.insert(e.sequence, e);
    }
    let last = *ordered.last_key_value()?.1;
    let mut gaps = last.sequence.saturating_sub(ordered.len() as u64);
    let mut failed_tools = 0;
    let mut errors = 0;
    let mut status = Status::Unknown;
    for e in ordered.values() {
        if e.session != last.session
            || e.source_id != last.source_id
            || e.source != last.source
            || e.sequence == 0
        {
            return None;
        }
        match e.kind {
            Kind::Started | Kind::TurnStarted | Kind::ToolStarted => status = Status::Running,
            Kind::ToolResult | Kind::FileChange => {
                failed_tools += usize::from(matches!(e.outcome, Outcome::Failed | Outcome::Denied));
                status = Status::Running;
            }
            Kind::Gap | Kind::Disconnected => {
                gaps = gaps.saturating_add(1);
                status = Status::Unknown;
            }
            Kind::Error => errors += 1,
            Kind::Idle => status = Status::Idle,
            Kind::Waiting | Kind::PermissionRequest => status = Status::Waiting,
            Kind::Ended => {
                status = match e.outcome {
                    Outcome::Succeeded => Status::Completed,
                    Outcome::Failed | Outcome::Denied => Status::Failed,
                    Outcome::Unknown => Status::Unknown,
                }
            }
        }
    }
    let stale = !matches!(last.kind, Kind::Ended | Kind::Disconnected)
        && (now.saturating_sub(last.received_at) >= SILENCE_MS || last.received_at > now);
    if stale || conflict {
        status = Status::Unknown;
    }
    Some(SessionState {
        session: last.session.clone(),
        source: last.source,
        origin: None,
        has_start: ordered.values().any(|e| e.kind == Kind::Started),
        status,
        last_at: last.received_at,
        events: ordered.len(),
        gaps,
        failed_tools,
        errors,
        stale,
        disconnected: last.kind == Kind::Disconnected,
        conflict,
    })
}
