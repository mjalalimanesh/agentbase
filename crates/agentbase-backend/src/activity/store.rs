use super::{Event, Hook, Kind, Origin, SessionState, Source, Status, summarize};
use crate::model::SessionId;
use crate::storage::{Store, StoreError};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::collections::BTreeMap;

pub const RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub const MAX_EVENTS: usize = 2048;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub struct Consent {
    pub enabled: bool,
    pub connections: bool,
    #[serde(skip)]
    pub(crate) generation: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(skip)]
    pub(crate) generation: i64,
    pub id: i64,
    pub snapshot_id: Option<i64>,
    pub snapshot_at: Option<u64>,
    pub conflict: bool,
    pub event: Event,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub consent: Consent,
    pub observed_at: u64,
    pub entries: Vec<Entry>,
    pub sessions: Vec<SessionState>,
}

pub(crate) fn consent(conn: &Connection) -> Result<Consent, StoreError> {
    Ok(conn.query_row(
        "SELECT enabled, generation, connections FROM activity_consent WHERE singleton = 1",
        [],
        |row| {
            Ok(Consent {
                enabled: row.get(0)?,
                generation: row.get(1)?,
                connections: row.get(2)?,
            })
        },
    )?)
}

fn prune(tx: &Transaction<'_>, now: u64) -> Result<(), StoreError> {
    tx.execute(
        "DELETE FROM events WHERE received_at < ?1 OR id IN
        (SELECT id FROM events ORDER BY id DESC LIMIT -1 OFFSET ?2)",
        params![now.saturating_sub(RETENTION_MS), MAX_EVENTS],
    )?;
    crate::history::prune(tx, now)
}

impl Store {
    pub fn activity_permission(&self) -> Result<Consent, StoreError> {
        let permission = consent(&self.conn)?;
        if !permission.enabled {
            return Err(StoreError::ConsentRequired);
        }
        Ok(permission)
    }

    /// A later opt-in never revives a previous pipe.
    pub fn set_activity_consent(&mut self, enabled: bool) -> Result<Consent, StoreError> {
        self.set_collection(enabled, false)
    }

    pub fn set_collection(
        &mut self,
        enabled: bool,
        connections: bool,
    ) -> Result<Consent, StoreError> {
        if connections && !enabled {
            return Err(StoreError::ConsentRequired);
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE activity_consent SET enabled = ?1, connections = ?2, generation = generation + 1
             WHERE singleton = 1 AND (enabled != ?1 OR connections != ?2)",
            params![enabled, connections],
        )?;
        let result = consent(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    /// Accept typed metadata only. The host has no HTTP route that accepts raw events.
    pub fn append_events(
        &mut self,
        permission: Consent,
        events: &[Event],
        now: u64,
    ) -> Result<usize, StoreError> {
        self.append_observation(permission, events, now, None)
    }

    pub fn append_observation(
        &mut self,
        permission: Consent,
        events: &[Event],
        now: u64,
        origin: Option<&Origin>,
    ) -> Result<usize, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        authorize(
            &tx,
            permission,
            origin.is_some()
                || events
                    .iter()
                    .any(|e| e.source == Source::ClaudeHook || e.session.parent_id.is_some()),
        )?;
        let inserted = insert(&tx, &self.workspace, permission, events, now, origin)?;
        prune(&tx, now)?;
        tx.commit()?;
        Ok(inserted)
    }

    /// Hook invocations can arrive in separate processes. Assign receipt order
    /// inside the same transaction that checks consent and saves the event.
    pub fn record_hook(
        &mut self,
        permission: Consent,
        hook: Hook,
        now: u64,
        origin: Option<&Origin>,
    ) -> Result<usize, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        authorize(&tx, permission, true)?;
        prune(&tx, now)?;
        let sequence: u64 = tx.query_row(
            "SELECT COALESCE(MAX(sequence), 0) + 1 FROM events WHERE session_id = ?1",
            [hook.session.id.as_str()],
            |r| r.get(0),
        )?;
        let event = hook.event(sequence, now);
        let inserted = insert(&tx, &self.workspace, permission, &[event], now, origin)?;
        prune(&tx, now)?;
        tx.commit()?;
        Ok(inserted)
    }

    pub fn activity(&mut self, now: u64) -> Result<Activity, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let activity = read(&tx, &self.workspace, now)?;
        tx.commit()?;
        Ok(activity)
    }

    /// Delete through the reviewed receipt ID. A racing arrival with a larger ID survives.
    pub fn purge_activity(&mut self, through: i64) -> Result<usize, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let count = tx.execute("DELETE FROM events WHERE id <= ?1", [through])?;
        tx.commit()?;
        Ok(count)
    }
}

fn authorize(
    tx: &Transaction<'_>,
    permission: Consent,
    additional: bool,
) -> Result<(), StoreError> {
    if !permission.enabled || (additional && !permission.connections) || permission != consent(tx)?
    {
        return Err(StoreError::ConsentRequired);
    }
    Ok(())
}

fn insert(
    tx: &Transaction<'_>,
    workspace: &crate::model::Workspace,
    permission: Consent,
    events: &[Event],
    now: u64,
    origin: Option<&Origin>,
) -> Result<usize, StoreError> {
    let mut inserted = 0;
    for e in events {
        if e.session.workspace != *workspace {
            return Err(StoreError::WrongWorkspace);
        }
        if e.version != 1 || e.sequence == 0 || e.received_at > now {
            return Err(StoreError::Schema);
        }
        if e.received_at < now.saturating_sub(RETENTION_MS) {
            continue;
        }
        let session_id = e.session.id.as_str();
        let previous: Option<String> = tx
            .query_row(
                "SELECT payload FROM events WHERE session_id = ?1 AND sequence = ?2",
                params![session_id, e.sequence],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(body) = previous {
            let mut prior: Event = serde_json::from_str(&body)?;
            prior.received_at = e.received_at;
            if &prior == e || e.kind == super::Kind::Disconnected {
                continue;
            }
            if prior.kind == super::Kind::Disconnected {
                // End-of-pipe is provisional. Replace it with delayed runtime evidence.
                tx.execute(
                    "DELETE FROM events WHERE session_id = ?1 AND sequence = ?2",
                    params![session_id, e.sequence],
                )?;
            } else {
                tx.execute(
                    "UPDATE events SET conflict = 1 WHERE session_id = ?1 AND sequence = ?2",
                    params![session_id, e.sequence],
                )?;
                continue;
            }
        }
        inserted += tx.execute("INSERT INTO events (session_id, sequence, received_at, payload, generation, snapshot_id)
                VALUES (?1, ?2, ?3, ?4, ?5,
                    (SELECT id FROM snapshots WHERE observed_at <= ?3 ORDER BY observed_at DESC, id DESC LIMIT 1))",
                params![session_id, e.sequence, e.received_at, serde_json::to_string(e)?,permission.generation])?;

        if e.kind == Kind::Started
            && let Some(origin) = origin
        {
            tx.execute(
                "INSERT INTO stream_origins (event_id, payload) VALUES (?1, ?2)",
                params![tx.last_insert_rowid(), serde_json::to_string(origin)?],
            )?;
        }
    }
    Ok(inserted)
}

/// Map the most recent retained start to its first observed origin. Later
/// replays and process reuse cannot rewrite the original observation.
fn origins(tx: &Transaction<'_>) -> Result<BTreeMap<i64, Origin>, StoreError> {
    tx.prepare("SELECT event_id, payload FROM stream_origins")?
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .map(|row| {
            let (id, payload) = row?;
            Ok((id, serde_json::from_str(&payload)?))
        })
        .collect()
}

/// Summary for the activity home. Avoid creating a database for projects the
/// user has never opened. Full events are fetched only for a selected project.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub enabled: bool,
    pub total: usize,
    pub running: usize,
    pub attention: usize,
    pub sessions: Vec<SessionState>,
}

pub fn overview(
    home: &std::path::Path,
    project: &crate::local::Project,
    now: u64,
) -> Result<Overview, StoreError> {
    let Some(mut store) = Store::existing(home, &project.workspace)? else {
        return Ok(Overview {
            enabled: false,
            total: 0,
            running: 0,
            attention: 0,
            sessions: vec![],
        });
    };
    let activity = store.activity(now)?;
    let mut sessions = activity.sessions;
    let total = sessions.len();
    let running = sessions
        .iter()
        .filter(|s| s.status == Status::Running)
        .count();
    let attention = sessions
        .iter()
        .filter(|s| {
            s.failed_tools > 0
                || s.gaps > 0
                || matches!(s.status, Status::Failed | Status::Waiting | Status::Unknown)
        })
        .count();
    sessions.truncate(20);
    Ok(Overview {
        enabled: activity.consent.enabled,
        total,
        running,
        attention,
        sessions,
    })
}

// Keep the event list and its snapshot links in one transaction when reading
// or acknowledging inbox evidence.
pub(crate) fn read(
    tx: &Transaction<'_>,
    workspace: &crate::model::Workspace,
    now: u64,
) -> Result<Activity, StoreError> {
    prune(tx, now)?;
    let permission = consent(tx)?;
    let rows = tx
        .prepare(
            "SELECT e.id, e.snapshot_id, s.observed_at, e.conflict, e.payload, e.generation
            FROM events e LEFT JOIN snapshots s ON s.id = e.snapshot_id ORDER BY e.id DESC",
        )?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, String>(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut entries = Vec::with_capacity(rows.len());
    for (id, snapshot_id, snapshot_at, conflict, payload, generation) in rows {
        let event: Event = serde_json::from_str(&payload)?;
        if event.session.workspace != *workspace {
            return Err(StoreError::WrongWorkspace);
        }
        if event.version != 1 {
            return Err(StoreError::Schema);
        }
        entries.push(Entry {
            generation,
            id,
            snapshot_id,
            snapshot_at,
            conflict,
            event,
        });
    }
    let mut groups = BTreeMap::<&SessionId, Vec<&Entry>>::new();
    for entry in &entries {
        groups
            .entry(&entry.event.session.id)
            .or_default()
            .push(entry);
    }
    let mut origins = origins(tx)?;
    let mut sessions = Vec::with_capacity(groups.len());
    for group in groups.values() {
        let mut state =
            summarize(group.iter().map(|entry| &entry.event), now).ok_or(StoreError::Schema)?;
        if let Some(start) = group
            .iter()
            .filter(|e| e.event.kind == Kind::Started)
            .max_by_key(|e| e.event.sequence)
        {
            state.origin = origins.remove(&start.id);
        }
        if group.iter().any(|e| e.conflict) {
            state.origin = None;
            state.conflict = true;
            state.status = Status::Unknown;
        }
        if (!permission.enabled
            || group
                .iter()
                .max_by_key(|e| e.event.sequence)
                .is_some_and(|last| last.generation != permission.generation))
            && matches!(
                state.status,
                Status::Running | Status::Waiting | Status::Idle
            )
        {
            state.status = Status::Unknown;
            state.disconnected = true;
        }
        sessions.push(state);
    }
    sessions.sort_by_key(|state| std::cmp::Reverse(state.last_at));
    Ok(Activity {
        consent: permission,
        observed_at: now,
        entries,
        sessions,
    })
}
