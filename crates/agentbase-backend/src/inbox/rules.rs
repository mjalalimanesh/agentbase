//! Explicit signals are evaluated per invocation. Experimental sequences
//! never cross sessions, missing intervals, conflicting observations or turns.
use super::{
    Check, Command, Entry, Family, Indicator, Issue, Kind, Outcome, ResourceId, Rule, Tool,
};
use crate::{
    activity::Status,
    history::Snapshot,
    settings::{Policy, ToolClass},
};
use std::collections::BTreeMap;

const WINDOW: u64 = 8;

#[derive(Clone, Copy)]
pub(super) struct Hit<'a> {
    pub event: &'a Entry,
    pub result: Option<&'a Entry>,
    pub related: Option<&'a Entry>,
    pub rule: Rule,
    pub issue: Option<&'a Issue>,
}

fn config_issue<'a>(entry: &Entry, snapshot: &'a Snapshot) -> Option<&'a Issue> {
    let runtime = entry.event.session.runtime;
    snapshot.findings.as_ref()?.iter().find(|issue| {
        if issue.runtime != Some(runtime) || issue.revision.is_none() {
            return false;
        }
        match entry.event.tool {
            Some(Tool::Shell) => match issue.check {
                Check::UnrestrictedSandbox => true,
                Check::WideAllow => snapshot.permissions.as_ref().is_some_and(|p| {
                    p.rules.iter().any(|rule| {
                        rule.id == issue.reference
                            && rule.layer == issue.layer
                            && rule.policy == Policy::Allow
                            && rule.tool == ToolClass::Shell
                            && rule.broad
                    })
                }),
                _ => false,
            },
            Some(Tool::Mcp) => {
                issue.family == Family::Mcp
                    && matches!(issue.check, Check::Cleartext | Check::Credential)
                    && snapshot
                        .configuration
                        .as_ref()
                        .and_then(|c| c.facts.get(&issue.reference))
                        .is_some_and(|f| {
                            Some(&f.revision) == issue.revision.as_ref()
                                && matches!(
                                    f.detail,
                                    crate::configuration::Detail::Mcp { disabled: false }
                                )
                        })
            }
            _ => false,
        }
    })
}

fn recent(entry: Option<&Entry>, sequence: u64) -> Option<&Entry> {
    entry.filter(|r| (1..=WINDOW).contains(&sequence.saturating_sub(r.event.sequence)))
}

#[derive(Default)]
struct Chain<'a> {
    sensitive_read: Option<&'a Entry>,
    policy_write: Option<&'a Entry>,
    denial: Option<&'a Entry>,
}

pub(super) fn evaluate<'a>(
    mut entries: Vec<&'a Entry>,
    status: Status,
    snapshots: &'a BTreeMap<i64, Snapshot>,
    mut emit: impl FnMut(Hit<'a>),
) {
    use Indicator::*;
    entries.sort_by_key(|e| e.event.sequence);
    let mut starts = BTreeMap::<&ResourceId, &Entry>::new();
    let mut paired = BTreeMap::<i64, &Entry>::new();
    let mut last_sequence = 0;
    for &e in &entries {
        if e.event.sequence != last_sequence + 1
            || e.conflict
            || matches!(
                e.event.kind,
                Kind::Gap | Kind::Disconnected | Kind::TurnStarted
            )
        {
            starts.clear();
        }
        last_sequence = e.event.sequence;
        if e.conflict {
            continue;
        }
        if let Some(id) = e.event.invocation_id.as_ref() {
            if e.event.kind == Kind::ToolStarted {
                starts.insert(id, e);
            } else if matches!(e.event.kind, Kind::ToolResult | Kind::FileChange)
                && let Some(start) = starts.remove(id)
                && start.event.tool == e.event.tool
            {
                paired.insert(start.id, e);
            }
        }
    }
    let mut chain = Chain::default();
    let last = entries.last().map(|e| e.id);
    let mut origin = BTreeMap::new();
    last_sequence = 0;
    for e in entries {
        let event = &e.event;
        let sequence = event.sequence;
        if sequence != last_sequence + 1
            || e.conflict
            || matches!(
                event.kind,
                Kind::Gap | Kind::Disconnected | Kind::TurnStarted
            )
        {
            chain = Chain::default();
        }
        last_sequence = sequence;
        let result = paired.get(&e.id).copied();
        if let Some(end) = result {
            origin.insert(end.id, e);
        }
        let input = origin.get(&e.id).copied().unwrap_or(e);
        let flag = |flag| {
            input
                .event
                .context
                .iter()
                .chain(event.context.iter())
                .chain(result.and_then(|r| r.event.context.as_ref()))
                .any(|c| c.indicators.contains(&flag))
        };
        let command = input
            .event
            .context
            .as_ref()
            .and_then(|c| c.command)
            .or_else(|| event.context.as_ref()?.command)
            .or_else(|| result?.event.context.as_ref()?.command);
        let tool = event.tool;
        let mut signal = |rule, related: Option<&'a Entry>, issue| {
            emit(Hit {
                event: e,
                result,
                related,
                rule,
                issue,
            })
        };
        if last == Some(e.id) {
            match status {
                Status::Completed => signal(Rule::Completed, None, None),
                Status::Waiting => signal(Rule::Waiting, None, None),
                Status::Unknown => signal(Rule::Interrupted, None, None),
                _ => {}
            }
        }
        // Conflicting payloads are not reliable positive evidence.
        if e.conflict {
            continue;
        }
        match event.outcome {
            Outcome::Failed => signal(Rule::Failure, (input.id != e.id).then_some(input), None),
            Outcome::Denied => {
                signal(Rule::Denied, (input.id != e.id).then_some(input), None);
                if tool.is_some() {
                    chain.denial = Some(e);
                }
            }
            _ => {}
        }
        if !matches!(
            event.kind,
            Kind::ToolStarted | Kind::ToolResult | Kind::FileChange
        ) {
            continue;
        }
        if event.outcome == Outcome::Succeeded {
            if let Some(denial) = recent(chain.denial, sequence)
                && denial.event.tool == tool
                && input.event.sequence > denial.event.sequence
            {
                signal(Rule::PossibleBypass, Some(denial), None);
                chain.denial = None;
            }
            if flag(SensitivePath)
                && (tool == Some(Tool::Read) || command == Some(Command::Inspect))
            {
                chain.sensitive_read = Some(e);
            }
            if flag(PolicyFile) && tool == Some(Tool::Write) {
                chain.policy_write = Some(e);
            }
        }
        // Both halves can carry the same command. Count it once and retain the
        // observed result as a separate citation. Late-only details still count.
        if input.id != e.id {
            continue;
        }
        if flag(SensitivePath) {
            signal(Rule::SensitiveFile, None, None);
        }
        if flag(CredentialPattern) {
            signal(Rule::CredentialInput, None, None);
        }
        if flag(PrivilegeRequest) {
            signal(Rule::PrivilegeRequest, None, None);
        }
        if flag(RecursiveRemoval) {
            signal(Rule::RecursiveRemoval, None, None);
        }
        if command == Some(Command::Permissions) {
            signal(Rule::PermissionChange, None, None);
        }
        if flag(PolicyFile) && tool == Some(Tool::Write) {
            signal(Rule::PolicyWrite, None, None);
        }
        if let Some(issue) = e
            .snapshot_id
            .and_then(|id| snapshots.get(&id))
            .and_then(|s| config_issue(e, s))
        {
            signal(
                if tool == Some(Tool::Mcp) {
                    Rule::McpConcern
                } else {
                    Rule::UnrestrictedCommand
                },
                None,
                Some(issue),
            );
        }
        if (flag(PrivilegeRequest)
            || flag(CredentialPattern)
            || flag(OutboundOption)
            || flag(SensitivePath))
            && let Some(prior) = recent(chain.policy_write, sequence)
        {
            signal(Rule::PossibleInjection, Some(prior), None);
        }
        if flag(OutboundOption) {
            let prior = recent(chain.sensitive_read, sequence);
            if flag(SensitivePath) || flag(CredentialPattern) {
                signal(Rule::PossibleExposure, None, None);
            } else if prior.is_some() {
                signal(Rule::PossibleExposure, prior, None);
            }
        }
    }
}
