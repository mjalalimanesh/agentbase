use super::*;
use crate::{
    activity::{self, RETENTION_MS},
    health,
    history::Snapshot,
    local::Project,
    storage::{Store, StoreError},
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    #[default]
    Open,
    Acknowledged,
    Investigating,
    Exception,
}
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub state: State,
    pub updated_at: Option<u64>,
    pub expires_at: Option<u64>,
}
impl Review {
    pub fn active(&self) -> bool {
        matches!(self.state, State::Open | State::Investigating)
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Duration {
    Hour,
    Day,
    Week,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, tag = "mode")]
pub enum Decision {
    Open {},
    Acknowledge {},
    Investigate {},
    Except { duration: Duration },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, tag = "action")]
pub enum Change {
    Review {
        id: ResourceId,
        stamp: RevisionId,
        decision: Decision,
    },
    Preferences {
        stamp: RevisionId,
        preferences: Preferences,
    },
    Reset {
        stamp: RevisionId,
    },
}

fn preferences(
    tx: &rusqlite::Connection,
    ws: &Workspace,
) -> Result<(Preferences, RevisionId), StoreError> {
    let data: Option<String> = tx
        .query_row(
            "SELECT preferences FROM inbox_preferences WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let value: Preferences = data
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default();
    if !value.valid() {
        return Err(StoreError::Schema);
    }
    let stamp = ws
        .resource("preferences/v1")
        .revision(&serde_json::to_vec(&value)?);
    Ok((value, stamp))
}

fn reviews(tx: &Transaction<'_>, groups: &mut [Group], now: u64) -> Result<(), StoreError> {
    tx.execute("DELETE FROM inbox_reviews WHERE expires_at <= ?1", [now])?;
    let mut q =
        tx.prepare("SELECT revision,mode,updated_at,expires_at FROM inbox_reviews WHERE alert=?1")?;
    for g in groups {
        let data = q
            .query_row([g.id.as_str()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, u64>(2)?,
                    r.get::<_, u64>(3)?,
                ))
            })
            .optional()?;
        if let Some((revision, mode, at, until)) = data {
            let state = match mode.as_str() {
                "acknowledged" if revision == g.revision.as_str() => State::Acknowledged,
                // Acknowledgements are for the precise reviewed set. A fresh
                // occurrence, result, gap resolution or changed snapshot reopens it.
                "acknowledged" => State::Open,
                "investigating" => State::Investigating,
                "exception" => State::Exception,
                _ => return Err(StoreError::Schema),
            };
            if state != State::Open {
                g.review = Review {
                    state,
                    updated_at: Some(at),
                    expires_at: Some(until),
                };
            }
        }
        g.stamp =
            g.id.revision(&serde_json::to_vec(&(&g.revision, g.review))?);
    }
    Ok(())
}

fn update_review(
    tx: &Transaction<'_>,
    g: &Group,
    decision: Decision,
    now: u64,
) -> Result<(), StoreError> {
    let key = g.id.as_str();
    tx.execute("DELETE FROM inbox_reviews WHERE alert=?1", [key])?;
    let (mode, ttl) = match decision {
        Decision::Open {} => return Ok(()),
        Decision::Acknowledge {} => ("acknowledged", RETENTION_MS),
        Decision::Investigate {} => ("investigating", RETENTION_MS),
        Decision::Except { duration } if g.category == Category::Security => (
            "exception",
            match duration {
                Duration::Hour => 3_600_000,
                Duration::Day => 86_400_000,
                Duration::Week => RETENTION_MS,
            },
        ),
        Decision::Except { .. } => return Err(StoreError::InvalidException),
    };
    if tx.query_row("SELECT COUNT(*) FROM inbox_reviews", [], |r| {
        r.get::<_, usize>(0)
    })? >= 4096
    {
        return Err(StoreError::Limit);
    }
    let anchor = g.examples.last().map(|c| c.event.id);
    let baseline = g.history.as_ref().map(|change| change.before);
    tx.execute("INSERT INTO inbox_reviews (alert, revision, updated_at, expires_at, mode, event_id, snapshot_id, baseline_id)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",params![key,g.revision.as_str(),now,now.saturating_add(ttl),mode,anchor,g.snapshot_id,baseline])?;
    Ok(())
}

fn evidence(tx: &Transaction<'_>, ws: &Workspace) -> Result<BTreeMap<i64, Snapshot>, StoreError> {
    let mut query = tx.prepare(
        "SELECT id,payload FROM snapshots WHERE id IN (SELECT DISTINCT snapshot_id FROM events)",
    )?;
    let mut rows = query.query([])?;
    let mut saved = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let mut snapshot: Snapshot = serde_json::from_str(&row.get::<_, String>(1)?)?;
        if snapshot.workspace != *ws {
            return Err(StoreError::WrongWorkspace);
        }
        if snapshot.version != 1 {
            return Err(StoreError::Schema);
        }
        // Runtime rules only need configuration evidence.
        snapshot.resources = vec![];
        saved.insert(row.get(0)?, snapshot);
    }
    Ok(saved)
}

fn read(
    tx: &Transaction<'_>,
    ws: &Workspace,
    now: u64,
    current: Option<&health::Report>,
) -> Result<Report, StoreError> {
    if current.is_some_and(|r| &r.workspace != ws) {
        return Err(StoreError::WrongWorkspace);
    }
    let activity = activity::read(tx, ws, now)?;
    let snapshots = evidence(tx, ws)?;
    let (history_coverage, changes) = crate::history::changes::read(tx, ws)?;
    let partial_history = history_coverage.partial > 0 || history_coverage.unavailable > 0;
    let mut groups = collect::collect(ws, &activity, &snapshots, changes, current);
    let (preferences, preference_stamp) = preferences(tx, ws)?;
    reviews(tx, &mut groups, now)?;
    let summary = collect::summarize(&mut groups, &preferences, now);
    let missing_snapshots = activity
        .entries
        .iter()
        .filter(|e| e.snapshot_id.is_none())
        .count();
    let incomplete_snapshots = snapshots
        .values()
        .filter(|s| s.incomplete() || s.findings.is_none())
        .count();
    let gaps = activity
        .sessions
        .iter()
        .filter(|s| s.gaps > 0 || s.conflict || s.disconnected || s.stale)
        .count();
    Ok(Report {
        workspace: ws.clone(),
        observed_at: now,
        enabled: activity.consent.enabled,
        checked_at: current.map(|r| r.observed_at),
        incomplete: partial_history
            || current.is_some_and(|r| r.incomplete)
            || summary.omitted > 0
            || gaps != 0
            || missing_snapshots != 0
            || incomplete_snapshots != 0,
        missing_snapshots,
        incomplete_snapshots,
        history_coverage,
        gaps,
        groups,
        summary,
        preferences,
        preference_stamp,
    })
}

impl Store {
    pub fn inbox(
        &mut self,
        now: u64,
        current: Option<&health::Report>,
    ) -> Result<Report, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = read(&tx, &self.workspace, now, current)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn update_inbox(
        &mut self,
        now: u64,
        current: Option<&health::Report>,
        change: Change,
    ) -> Result<Report, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut report = read(&tx, &self.workspace, now, current)?;
        match change {
            Change::Review {
                id,
                stamp,
                decision,
            } => {
                let group = report
                    .groups
                    .iter()
                    .find(|g| g.id == id && g.stamp == stamp)
                    .ok_or(StoreError::Conflict)?;
                update_review(&tx, group, decision, now)?;
            }
            Change::Preferences { stamp, preferences } => {
                if stamp != report.preference_stamp {
                    return Err(StoreError::Conflict);
                }
                if !preferences.valid() {
                    return Err(StoreError::InvalidPreferences);
                }
                tx.execute(
                    "INSERT INTO inbox_preferences(singleton,preferences) VALUES(1,?1)
                    ON CONFLICT(singleton) DO UPDATE SET preferences=excluded.preferences",
                    [serde_json::to_string(&preferences)?],
                )?;
            }
            Change::Reset { stamp } => {
                if stamp != report.preference_stamp {
                    return Err(StoreError::Conflict);
                }
                tx.execute("DELETE FROM inbox_preferences", [])?;
            }
        }
        // Return a fresh projection using the same evidence and committed decisions.
        if report.summary.omitted > 0 {
            report = read(&tx, &self.workspace, now, current)?;
        } else {
            for g in &mut report.groups {
                g.review = Review::default();
                g.notify = false;
            }
            reviews(&tx, &mut report.groups, now)?;
            (report.preferences, report.preference_stamp) = preferences(&tx, &self.workspace)?;
            report.summary = collect::summarize(&mut report.groups, &report.preferences, now);
        }
        tx.commit()?;
        Ok(report)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Digest {
    pub summary: Summary,
    pub incomplete: bool,
    pub recent: Vec<Brief>,
    pub notifications: Vec<RevisionId>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub kind: Option<Kind>,
    pub tool: Option<Tool>,
    pub experimental: bool,
    pub id: ResourceId,
    pub rule: Rule,
    pub category: Category,
    pub runtime: Option<Runtime>,
    pub severity: Severity,
    pub count: usize,
    pub latest_at: u64,
}

pub fn overview(home: &Path, project: &Project, now: u64) -> Result<Digest, StoreError> {
    let Some(mut store) = Store::existing(home, &project.workspace)? else {
        return Ok(Digest {
            summary: Summary::default(),
            incomplete: false,
            recent: vec![],
            notifications: vec![],
        });
    };
    let report = store.inbox(now, None)?;
    let recent = report
        .groups
        .iter()
        .filter(|g| g.review.active())
        .take(20)
        .map(|g| Brief {
            kind: g.examples.last().map(|e| e.event.kind),
            tool: g.tool,
            experimental: g.experimental,
            id: g.id.clone(),
            rule: g.rule,
            category: g.category,
            runtime: g.runtime,
            severity: g.severity,
            count: g.count,
            latest_at: g.latest_at,
        })
        .collect();
    let notifications = report
        .groups
        .iter()
        .filter(|g| g.notify)
        .take(32)
        .map(|g| g.revision.clone())
        .collect();
    Ok(Digest {
        summary: report.summary,
        incomplete: report.incomplete,
        recent,
        notifications,
    })
}

// The passive notification poll skips disabled projects and never returns
// project names, finding labels, times, source identifiers or event details.
pub fn notices(home: &Path, project: &Project, now: u64) -> Result<Vec<RevisionId>, StoreError> {
    let Some(mut store) = Store::existing(home, &project.workspace)? else {
        return Ok(vec![]);
    };
    let (prefs, _) = preferences(&store.conn, &project.workspace)?;
    if !prefs.enabled {
        return Ok(vec![]);
    }
    Ok(store
        .inbox(now, None)?
        .groups
        .into_iter()
        .filter(|g| g.notify)
        .take(32)
        .map(|g| g.revision)
        .collect())
}
