use super::{Event, SessionState, Status, summarize};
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
    #[serde(skip)]
    generation: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(skip)]
    generation: i64,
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

fn consent(conn: &Connection) -> Result<Consent, StoreError> {
    Ok(conn.query_row(
        "SELECT enabled, generation FROM activity_consent WHERE singleton = 1",
        [],
        |row| {
            Ok(Consent {
                enabled: row.get(0)?,
                generation: row.get(1)?,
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
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE activity_consent SET enabled = ?1, generation = generation + 1
             WHERE singleton = 1 AND enabled != ?1",
            [enabled],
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
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !permission.enabled || permission != consent(&tx)? {
            return Err(StoreError::ConsentRequired);
        }
        let mut inserted = 0;
        for e in events {
            if e.session.workspace != self.workspace {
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
        }
        prune(&tx, now)?;
        tx.commit()?;
        Ok(inserted)
    }

    pub fn activity(&mut self, now: u64) -> Result<Activity, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune(&tx, now)?;
        let permission = consent(&tx)?;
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
        tx.commit()?;
        let mut entries = Vec::with_capacity(rows.len());
        for (id, snapshot_id, snapshot_at, conflict, payload, generation) in rows {
            let event: Event = serde_json::from_str(&payload)?;
            if event.session.workspace != self.workspace {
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
        let mut sessions = Vec::with_capacity(groups.len());
        for group in groups.values() {
            let mut state =
                summarize(group.iter().map(|entry| &entry.event), now).ok_or(StoreError::Schema)?;
            if group.iter().any(|e| e.conflict) {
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
    let ws = &project.workspace;
    let db = home
        .join(".skillhub/agentbase")
        .join(ws.resource("storage/v1").as_str())
        .join("history.sqlite3");
    if !db.try_exists().map_err(|_| StoreError::UnsafePath)? {
        return Ok(Overview {
            enabled: false,
            total: 0,
            running: 0,
            attention: 0,
            sessions: vec![],
        });
    }
    let activity = Store::open(home, ws)?.activity(now)?;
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
