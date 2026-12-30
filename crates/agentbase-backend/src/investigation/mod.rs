//! Compare retained observations. Only explicit session or invocation identities
//! link records. Temporal proximity is never treated as evidence of causation.
mod summary;
mod worktrees;
use crate::activity::{Activity, Command, Entry, Kind, Outcome, Status, Tool};
use crate::comparison::{Comparison, compare};
use crate::model::{ResourceId, SessionId, Workspace};
use crate::registry::Runtime;
use crate::storage::{Store, StoreError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub use worktrees::{Candidate, Worktrees};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub subject: SessionId,
    pub baseline: Option<SessionId>,
    pub focus: Option<ResourceId>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Lead {
    Denied,
    NonZeroExit,
    FailedTool,
    FailedRun,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Match {
    SameCategory,
    SameTool,
    EndOnly,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Investigation {
    pub version: u8,
    pub workspace: Workspace,
    pub observed_at: u64,
    pub subject: Run,
    pub lead: Lead,
    pub baseline: Option<Run>,
    pub alignment: Option<Match>,
    pub comparison: Option<Comparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktrees: Option<Worktrees>,
    pub summary: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: SessionId,
    pub runtime: Runtime,
    pub status: Status,
    pub gaps: u64,
    pub failed_tools: usize,
    pub steps: Vec<Step>,
    pub focus_index: usize,
    pub snapshots: usize,
    pub parent: Option<SessionId>,
    pub children: Vec<SessionId>,
    pub unresolved_parent: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub sequence: u64,
    pub received_at: u64,
    pub evidence: ResourceId,
    pub kind: Kind,
    pub outcome: Outcome,
    pub tool: Option<Tool>,
    pub exit_code: Option<i32>,
    pub command: Option<Command>,
    pub invocation_start: Option<ResourceId>,
    pub snapshot_id: Option<i64>,
    pub snapshot_at: Option<u64>,
}

impl Step {
    fn failure(&self) -> Option<Lead> {
        if self.outcome == Outcome::Denied {
            return Some(Lead::Denied);
        }
        if self.outcome != Outcome::Failed {
            return None;
        }
        Some(match self.kind {
            Kind::ToolResult | Kind::FileChange if self.exit_code.is_some_and(|n| n != 0) => {
                Lead::NonZeroExit
            }
            Kind::ToolResult | Kind::FileChange => Lead::FailedTool,
            Kind::Ended => Lead::FailedRun,
            _ => Lead::Error,
        })
    }
}

fn reconstruct(activity: &Activity, id: &SessionId) -> Result<Run, StoreError> {
    let session = activity
        .sessions
        .iter()
        .find(|s| s.session.id == *id)
        .ok_or(StoreError::Missing)?;
    if session.conflict {
        return Err(StoreError::Ineligible);
    }
    let mut rows = activity
        .entries
        .iter()
        .filter(|r| r.event.session.id == *id)
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| row.event.sequence);
    let mut calls = BTreeMap::<_, Option<&Entry>>::new();
    let mut snapshots = BTreeSet::new();
    let mut steps = vec![];
    for row in rows {
        let e = &row.event;
        if let Some(id) = row.snapshot_id {
            snapshots.insert(id);
        }
        let mut start = None;
        if let Some(key) = &e.invocation_id {
            match e.kind {
                Kind::ToolStarted => {
                    calls
                        .entry(key)
                        .and_modify(|item| *item = None)
                        .or_insert(Some(row));
                }
                Kind::ToolResult | Kind::FileChange => {
                    start = calls
                        .remove(key)
                        .flatten()
                        .filter(|r| r.event.tool == e.tool);
                }
                _ => {}
            }
        }
        let command = e
            .context
            .as_ref()
            .and_then(|c| c.command)
            .or_else(|| start.and_then(|s| s.event.context.as_ref()?.command));
        steps.push(Step {
            sequence: e.sequence,
            received_at: e.received_at,
            evidence: e.evidence.clone(),
            kind: e.kind,
            outcome: e.outcome,
            tool: e.tool,
            exit_code: e.exit_code,
            command,
            invocation_start: start.map(|r| r.event.evidence.clone()),
            snapshot_id: row.snapshot_id,
            snapshot_at: row.snapshot_at,
        });
    }
    if steps.is_empty() {
        return Err(StoreError::Missing);
    }
    // Caller-supplied parent observations must resolve in this same workspace.
    // Ignore cyclic and conflicting links. CLI streams alone supply no parents.
    let valid_link = |child: &SessionId, parent: &SessionId| -> bool {
        if !activity.sessions.iter().any(|s| {
            s.session.id == *child
                && !s.conflict
                && (s.source != crate::activity::Source::ClaudeHook || s.has_start)
        }) {
            return false;
        }
        let mut visited = BTreeSet::from([child.clone()]);
        let mut next = Some(parent);
        while let Some(current) = next {
            if !visited.insert(current.clone()) {
                return false;
            }
            let Some(matched) = activity
                .sessions
                .iter()
                .find(|s| s.session.id == *current && !s.conflict && s.has_start)
            else {
                return false;
            };
            next = matched.session.parent_id.as_ref();
        }
        true
    };
    let parent = session
        .session
        .parent_id
        .clone()
        .filter(|p| valid_link(id, p));
    let children = activity
        .sessions
        .iter()
        .filter(|s| {
            !s.conflict && s.session.parent_id.as_ref() == Some(id) && valid_link(&s.session.id, id)
        })
        .map(|s| s.session.id.clone())
        .collect();
    Ok(Run {
        id: id.clone(),
        runtime: session.session.runtime,
        status: session.status,
        gaps: session.gaps,
        failed_tools: session.failed_tools,
        steps,
        focus_index: 0,
        snapshots: snapshots.len(),
        unresolved_parent: session.session.parent_id.is_some() && parent.is_none(),
        parent,
        children,
    })
}

impl Run {
    pub fn focus(&self) -> &Step {
        &self.steps[self.focus_index]
    }

    fn failure(&mut self, focus: Option<&ResourceId>) -> Result<Lead, StoreError> {
        let eligible = self.steps.iter().enumerate().filter_map(|(index, s)| {
            if focus.is_some_and(|id| *id != s.evidence) {
                return None;
            }
            Some((index, s.failure()?))
        });
        // Prefer a concrete tool outcome over ancillary runtime diagnostics.
        let (index, lead) = eligible
            .min_by_key(|(i, lead)| {
                (
                    match lead {
                        Lead::Denied | Lead::NonZeroExit | Lead::FailedTool => 0,
                        Lead::FailedRun => 1,
                        Lead::Error => 2,
                    },
                    *i,
                )
            })
            .ok_or(StoreError::Ineligible)?;
        self.focus_index = index;
        Ok(lead)
    }

    fn align(&mut self, failure: &Step) -> Result<Match, StoreError> {
        if self.status != Status::Completed || self.failed_tools > 0 {
            return Err(StoreError::Ineligible);
        }
        let mut results = self.steps.iter().enumerate().filter(|(_, s)| {
            matches!(s.kind, Kind::ToolResult | Kind::FileChange)
                && s.outcome == Outcome::Succeeded
                && s.tool.is_some()
                && s.tool == failure.tool
        });
        let (index, alignment) = if let Some((i, _)) = results.clone().rfind(|(_, s)| {
            s.command.is_some() && s.command != Some(Command::Other) && s.command == failure.command
        }) {
            (i, Match::SameCategory)
        } else if let Some((i, _)) = results.next_back() {
            (i, Match::SameTool)
        } else {
            (self.steps.len() - 1, Match::EndOnly)
        };
        self.focus_index = index;
        Ok(alignment)
    }
}

impl Store {
    pub fn investigate(
        &mut self,
        selection: &Selection,
        now: u64,
    ) -> Result<Investigation, StoreError> {
        let activity = self.activity(now)?;
        let mut subject = reconstruct(&activity, &selection.subject)?;
        let lead = subject.failure(selection.focus.as_ref())?;
        let mut baseline = None;
        let mut alignment = None;
        let mut comparison = None;
        if let Some(id) = &selection.baseline {
            if id == &selection.subject {
                return Err(StoreError::Ineligible);
            }
            let mut previous = reconstruct(&activity, id)?;
            alignment = Some(previous.align(subject.focus())?);
            if let (Some(a), Some(b)) = (previous.focus().snapshot_id, subject.focus().snapshot_id)
            {
                let before = self.load(a, now)?;
                let after = self.load(b, now)?;
                comparison = Some(compare(&before, &after)?);
            }
            baseline = Some(previous);
        }
        let mut report = Investigation {
            version: 1,
            workspace: self.workspace.clone(),
            observed_at: now,
            subject,
            lead,
            baseline,
            alignment,
            comparison,
            worktrees: None,
            summary: String::new(),
        };
        report.summary = summary::render(&report);
        Ok(report)
    }
}
