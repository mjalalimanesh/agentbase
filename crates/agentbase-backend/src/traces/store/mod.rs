mod combine;
use super::{
    Analysis, Format, Graph, LinkState, Security, Trace, TraceError, analyze, assemble, assess,
    audit, project,
};
use crate::model::{ResourceId, RevisionId};
use crate::storage::Store;
use combine::combine;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_TRACES: usize = 24;
const DAY: u64 = 86_400_000;
type Result<T> = std::result::Result<T, TraceError>;

impl From<rusqlite::Error> for TraceError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}
impl From<serde_json::Error> for TraceError {
    fn from(_: serde_json::Error) -> Self {
        Self::Storage
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub graph: Graph,
    pub analysis: Analysis,
    pub security: Security,
    pub audit: String,
}

impl Report {
    pub fn new(trace: &Trace) -> Self {
        let graph = assemble(trace);
        let analysis = analyze(&graph);
        let security = assess(&graph);
        let audit = audit(&graph, &analysis, &security);
        Self {
            graph,
            analysis,
            security,
            audit,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Summary {
    pub id: ResourceId,
    pub revision: RevisionId,
    pub first_at: u64,
    pub updated_at: u64,
    pub expires_at: u64,
    pub keep_days: u8,
    pub spans: usize,
    pub sources: BTreeSet<Format>,
    pub gaps: usize,
    pub incidents: usize,
    pub failures: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub version: u8,
    pub project: ResourceId,
    pub capacity: usize,
    pub records: Vec<Summary>,
}

#[derive(Serialize)]
pub struct Detail {
    pub summary: Summary,
    pub report: Report,
}

#[derive(Serialize, Debug, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Create,
    Extend,
    Replay,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub change: Change,
    pub review: RevisionId,
    pub keep_days: u8,
    pub expires_at: Option<u64>,
    pub added_spans: usize,
    pub updated_spans: usize,
    pub added_links: usize,
    pub added_findings: usize,
    pub report: Report,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Import {
    pub project: ResourceId,
    pub document: String,
    pub keep_days: u8,
    pub review_sensitive: bool,
}

fn bump(tx: &Connection) -> Result<()> {
    tx.execute(
        "UPDATE trace_grants SET generation=generation+1 WHERE singleton=1",
        [],
    )?;
    Ok(())
}

fn prune(tx: &Connection, now: u64) -> Result<()> {
    if tx.execute("DELETE FROM traces WHERE expires_at<=?1", [now])? > 0 {
        bump(tx)?;
    }
    Ok(())
}

fn load(
    tx: &Connection,
    project: &ResourceId,
    id: &ResourceId,
) -> Result<Option<(Summary, Trace)>> {
    let row: Option<(String, String, String)> = tx
        .query_row(
            "SELECT summary,payload,revision FROM traces WHERE id=?1",
            [id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((metadata, payload, revision)) = row else {
        return Ok(None);
    };
    let summary: Summary = serde_json::from_str(&metadata)?;
    let trace: Trace = serde_json::from_str(&payload)?;
    if trace.version != 1
        || trace.project != *project
        || trace.id != *id
        || summary.id != *id
        || summary.revision.as_str() != revision
    {
        return Err(TraceError::Storage);
    }
    Ok(Some((summary, trace)))
}

struct Reviewed {
    previous: Option<Summary>,
    combined: Trace,
    preview: Preview,
}

fn review(tx: &Connection, batch: &Trace, days: u8) -> Result<Reviewed> {
    let existing = load(tx, &batch.project, &batch.id)?;
    let (previous, prior) = existing.unzip();
    if prior.is_none()
        && tx.query_row("SELECT COUNT(*) FROM traces", [], |r| r.get::<_, usize>(0))? >= MAX_TRACES
    {
        return Err(TraceError::Limit);
    }
    let combined = match &prior {
        None => batch.clone(),
        Some(old) => combine(old, batch)?,
    };
    let change = match &prior {
        None => Change::Create,
        Some(old) if *old == combined => Change::Replay,
        _ => Change::Extend,
    };
    let (instance, generation): (Vec<u8>, i64) = tx.query_row(
        "SELECT instance,generation FROM trace_grants WHERE singleton=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let keep_days = previous.as_ref().map_or(days, |r| r.keep_days);
    let review = RevisionId::derive(&[
        b"trace-review/v1",
        &instance,
        &generation.to_le_bytes(),
        &[keep_days],
        &serde_json::to_vec(batch)?,
        &serde_json::to_vec(&combined)?,
    ]);
    let updated_spans = prior.as_ref().map_or(0, |old| {
        old.spans
            .iter()
            .filter(|(id, span)| combined.spans.get(id) != Some(*span))
            .count()
    });
    let preview = Preview {
        change,
        review,
        keep_days,
        expires_at: previous.as_ref().map(|r| r.expires_at),
        added_spans: combined.spans.len() - prior.as_ref().map_or(0, |t| t.spans.len()),
        updated_spans,
        added_links: combined.links.len() - prior.as_ref().map_or(0, |t| t.links.len()),
        added_findings: combined.findings.len() - prior.as_ref().map_or(0, |t| t.findings.len()),
        report: Report::new(&combined),
    };
    Ok(Reviewed {
        previous,
        combined,
        preview,
    })
}

fn persist(
    tx: &Connection,
    reviewed: Reviewed,
    expected: &RevisionId,
    now: u64,
) -> Result<Summary> {
    let Reviewed {
        previous,
        combined,
        preview,
    } = reviewed;
    // A response may have been lost after commit. Repeating the most recent
    // accepted review can return that receipt but must never write it again.
    if preview.change == Change::Replay
        && let Some(summary) = previous
    {
        if summary.revision != *expected && preview.review != *expected {
            return Err(TraceError::Stale);
        }
        return Ok(summary);
    }
    if preview.review != *expected {
        return Err(TraceError::Stale);
    }
    let first_at = previous.map_or(now, |r| r.first_at);
    let expires_at = first_at
        .checked_add(DAY * u64::from(preview.keep_days))
        .ok_or(TraceError::Number)?;
    let graph = &preview.report.graph;
    let summary = Summary {
        id: combined.id.clone(),
        revision: preview.review,
        first_at,
        updated_at: now,
        expires_at,
        keep_days: preview.keep_days,
        spans: combined.spans.len(),
        sources: combined.spans.values().map(|s| s.format).collect(),
        gaps: graph.gaps.len()
            + graph.spans.iter().map(|s| s.gaps.len()).sum::<usize>()
            + graph
                .relationships
                .iter()
                .filter(|e| e.state == LinkState::Unresolved || e.timing_mismatch)
                .count(),
        incidents: preview.report.security.incidents.len(),
        failures: graph
            .spans
            .iter()
            .filter(|s| s.outcome == super::Outcome::Failed)
            .count(),
    };
    tx.execute("INSERT INTO traces(id,revision,first_at,updated_at,expires_at,summary,payload)
        VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET
        revision=excluded.revision, updated_at=excluded.updated_at, summary=excluded.summary, payload=excluded.payload",
        params![summary.id.as_str(),summary.revision.as_str(),first_at,now,expires_at,
            serde_json::to_string(&summary)?,serde_json::to_string(&combined)?])?;
    bump(tx)?;
    Ok(summary)
}

impl Store {
    fn trace_project(&self, project: &ResourceId) -> Result<()> {
        if self.workspace.resource("traces/project/v1") != *project {
            return Err(TraceError::Scope);
        }
        Ok(())
    }

    // Expired data is removed even when an operation subsequently finds a
    // missing ID. Roll back the operation independently if a write fails.
    fn trace_access<T>(&mut self, now: u64, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune(&tx, now)?;
        let result = {
            let savepoint = tx.savepoint()?;
            let result = f(&savepoint);
            if result.is_ok() {
                savepoint.commit()?;
            }
            result
        };
        tx.commit()?;
        result
    }

    pub fn traces(&mut self, now: u64) -> Result<Index> {
        let project = self.workspace.resource("traces/project/v1");
        self.trace_access(now, |tx| {
            let mut list = tx.prepare("SELECT summary FROM traces ORDER BY updated_at DESC, id")?;
            let records = list
                .query_map([], |r| r.get::<_, String>(0))?
                .map(|row| Ok(serde_json::from_str::<Summary>(&row?)?))
                .collect::<Result<Vec<_>>>()?;
            Ok(Index {
                version: 1,
                project,
                capacity: MAX_TRACES,
                records,
            })
        })
    }

    pub fn trace(&mut self, project: &ResourceId, id: &ResourceId, now: u64) -> Result<Detail> {
        self.trace_project(project)?;
        self.trace_access(now, |tx| {
            let (summary, trace) = load(tx, project, id)?.ok_or(TraceError::Missing)?;
            Ok(Detail {
                summary,
                report: Report::new(&trace),
            })
        })
    }

    fn batch(&self, import: &Import) -> Result<Trace> {
        self.trace_project(&import.project)?;
        if !import.review_sensitive {
            return Err(TraceError::Consent);
        }
        if !matches!(import.keep_days, 1 | 7 | 30) {
            return Err(TraceError::Retention);
        }
        project(&self.workspace, &import.document)
    }

    pub fn preview_trace(&mut self, import: &Import, now: u64) -> Result<Preview> {
        let batch = self.batch(import)?;
        self.trace_access(now, |tx| Ok(review(tx, &batch, import.keep_days)?.preview))
    }

    pub fn import_trace(
        &mut self,
        import: &Import,
        expected: &RevisionId,
        now: u64,
    ) -> Result<Summary> {
        let batch = self.batch(import)?;
        self.trace_access(now, |tx| {
            persist(tx, review(tx, &batch, import.keep_days)?, expected, now)
        })
    }

    pub fn delete_trace(
        &mut self,
        project: &ResourceId,
        id: &ResourceId,
        revision: &RevisionId,
        now: u64,
    ) -> Result<()> {
        self.trace_project(project)?;
        self.trace_access(now, |tx| {
            let (record, _) = load(tx, project, id)?.ok_or(TraceError::Missing)?;
            if record.revision != *revision {
                return Err(TraceError::Stale);
            }
            tx.execute("DELETE FROM traces WHERE id=?1", [id.as_str()])?;
            bump(tx)?;
            Ok(())
        })
    }
}
