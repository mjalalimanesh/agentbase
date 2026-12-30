//! Home displays a bounded selection per filter. Count all retained sessions
//! first so that newer completions can never hide an older running session.
use super::{Activity, Command, Entry, Invocations, Kind, Outcome, SessionState, Status, Tool};
use crate::{
    local::Project,
    model::{ResourceId, SessionId},
    storage::{Store, StoreError},
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

const LIMIT: usize = 20;

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub enabled: bool,
    pub total: usize,
    pub running: usize,
    pub attention: usize,
    pub sessions: Vec<OverviewRow>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Group {
    Recent,
    Running,
    Attention,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewRow {
    #[serde(flatten)]
    pub state: SessionState,
    pub groups: Vec<Group>,
    pub action: Option<Action>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub sequence: u64,
    pub received_at: u64,
    pub evidence: ResourceId,
    pub kind: Kind,
    pub tool: Option<Tool>,
    pub outcome: Outcome,
    pub exit_code: Option<i32>,
    pub command: Option<Command>,
    pub command_source: Option<ResourceId>,
}

fn latest(mut rows: Vec<&Entry>) -> Option<Action> {
    rows.sort_by_key(|r| r.event.sequence);
    let mut calls = Invocations::default();
    let mut latest = None;
    for row in rows {
        let event = &row.event;
        let call = calls.observe(row);
        if matches!(
            event.kind,
            Kind::ToolStarted
                | Kind::ToolResult
                | Kind::FileChange
                | Kind::Error
                | Kind::PermissionRequest
        ) {
            latest = Some((event, call));
        }
    }
    let (event, call) = latest?;
    let category = |row: &super::Event| row.context.as_ref()?.command;
    let (command, command_source) = match category(event) {
        Some(cmd) => (Some(cmd), None),
        None => match call.and_then(|s| Some((category(&s.event)?, s))) {
            Some((cmd, s)) => (Some(cmd), Some(s.event.evidence.clone())),
            None => (None, None),
        },
    };
    Some(Action {
        sequence: event.sequence,
        received_at: event.received_at,
        evidence: event.evidence.clone(),
        kind: event.kind,
        tool: event.tool,
        outcome: event.outcome,
        exit_code: event.exit_code,
        command,
        command_source,
    })
}

fn summarize(activity: Activity) -> Overview {
    let mut rows = BTreeMap::<&SessionId, Vec<&Entry>>::new();
    for entry in &activity.entries {
        rows.entry(&entry.event.session.id).or_default().push(entry);
    }
    let mut summary = Overview {
        enabled: activity.consent.enabled,
        ..Overview::default()
    };
    for mut state in activity.sessions {
        let mut groups = Vec::new();
        let mut include = |group, count: &mut usize| {
            *count += 1;
            if *count <= LIMIT {
                groups.push(group);
            }
        };
        include(Group::Recent, &mut summary.total);
        if state.status == Status::Running {
            include(Group::Running, &mut summary.running);
        }
        if state.failed_tools > 0
            || state.errors > 0
            || state.gaps > 0
            || matches!(
                state.status,
                Status::Failed | Status::Waiting | Status::Unknown
            )
        {
            include(Group::Attention, &mut summary.attention);
        }
        if groups.is_empty() {
            continue;
        }
        // Branch and process context belong only in a selected project.
        state.origin = None;
        let action = if state.conflict {
            None
        } else {
            rows.remove(&state.session.id).and_then(latest)
        };
        summary.sessions.push(OverviewRow {
            state,
            groups,
            action,
        });
    }
    summary
}

/// Never initialize a database merely because a project was discovered.
pub fn overview(home: &Path, project: &Project, now: u64) -> Result<Overview, StoreError> {
    let Some(mut store) = Store::existing(home, &project.workspace)? else {
        return Ok(Overview::default());
    };
    Ok(summarize(store.activity(now)?))
}
