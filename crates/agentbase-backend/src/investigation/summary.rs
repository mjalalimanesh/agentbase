//! Plain text only. All interpolated fields are typed identifiers, numbers,
//! fixed integration labels or enums. No caller-provided text or paths.
use super::{Investigation, Lead, Match, Run, Step};
use crate::activity::{Kind, Outcome};
use crate::configuration::{Detail, Fact};
use std::{collections::BTreeSet, fmt::Write};

fn setting(fact: Option<&Fact>) -> String {
    let Some(fact) = fact else {
        return "not observed".into();
    };
    match &fact.detail {
        Detail::Codex { key, value } => format!(
            "{} = {}",
            serde_json::to_value(key).unwrap().as_str().unwrap(),
            serde_json::to_value(value).unwrap().as_str().unwrap()
        ),
        Detail::Claude { key, value } => format!("{} = {value}", key.spelling()),
        Detail::Hook {
            trigger, handler, ..
        } => format!(
            "{trigger:?} {handler:?} hook {}",
            &fact.revision.as_str()[..10]
        ),
        Detail::WritableRoots { count } => format!("{count} writable roots"),
        Detail::Instruction => format!("instruction {}", &fact.revision.as_str()[..10]),
        Detail::Mcp { .. } => format!("MCP declaration {}", &fact.revision.as_str()[..10]),
        Detail::File => "settings file".into(),
    }
}

fn step_text(step: &Step) -> String {
    let mut parts = vec![
        match step.kind {
            Kind::Started => "Session start",
            Kind::TurnStarted => "Turn start",
            Kind::ToolStarted => "Tool call",
            Kind::ToolResult => "Tool result",
            Kind::FileChange => "File change",
            Kind::Error => "Runtime error",
            Kind::Idle => "Idle",
            Kind::Waiting => "Waiting",
            Kind::PermissionRequest => "Permission requested",
            Kind::Ended => "Run ended",
            Kind::Gap => "Evidence gap",
            Kind::Disconnected => "Stream disconnected",
        }
        .to_owned(),
    ];
    if let Some(tool) = step.tool {
        parts.push(format!("{tool:?}"));
    }
    if let Some(command) = step.command {
        parts.push(format!("{command:?} category"));
    }
    if step.outcome != Outcome::Unknown {
        parts.push(format!("{:?}", step.outcome));
    }
    if let Some(exit) = step.exit_code {
        parts.push(format!("exit {exit}"));
    }
    if let Some(id) = step.snapshot_id {
        parts.push(format!("snapshot #{id}"));
    }
    parts.join(" · ")
}

fn cite_run(output: &mut String, title: &str, run: &Run) {
    let id = &run.id.as_str()[..16];
    let end = run.steps.last().expect("retained session");
    writeln!(
        output,
        "\n{title} · {} · session {id}",
        run.runtime.integration().name
    )
    .unwrap();
    writeln!(
        output,
        "Status {:?} · failed tool results {} · evidence gaps {} [session {id} through event {}]",
        run.status,
        run.failed_tools,
        run.gaps,
        &end.evidence.as_str()[..16]
    )
    .unwrap();
    if run.errors > 0 {
        writeln!(
            output,
            "Runtime errors {} [session {id} through event {}]",
            run.errors,
            &end.evidence.as_str()[..16]
        )
        .unwrap();
    }
    let mut indices = BTreeSet::from([0, run.steps.len() - 1]);
    indices.extend(run.focus_index.saturating_sub(3)..=run.focus_index);
    for index in indices {
        let s = &run.steps[index];
        let marker = if index == run.focus_index {
            "Selected"
        } else {
            "Step"
        };
        writeln!(
            output,
            "{marker} {} · {} [event {}]",
            s.sequence,
            step_text(s),
            &s.evidence.as_str()[..16]
        )
        .unwrap();
    }
    if let Some(parent) = &run.parent {
        writeln!(
            output,
            "Recorded parent {} [session {id}]",
            &parent.as_str()[..16]
        )
        .unwrap();
    }
    for child in run.children.iter().take(8) {
        writeln!(
            output,
            "Linked session {} [parent {id}]",
            &child.as_str()[..16]
        )
        .unwrap();
    }
    if let (Some(snapshot), Some(at)) = (run.focus().snapshot_id, run.focus().snapshot_at) {
        writeln!(
            output,
            "Snapshot #{snapshot} observed at {at} ms UTC [event {}]",
            &run.focus().evidence.as_str()[..16]
        )
        .unwrap();
    } else {
        writeln!(
            output,
            "No retained snapshot at the selected step [event {}]",
            &run.focus().evidence.as_str()[..16]
        )
        .unwrap();
    }
}

pub(super) fn render(report: &Investigation) -> String {
    let mut output = format!(
        "AgentBase investigation v1\nProject {} · observation {} ms UTC\nLocal evidence references use ID prefixes. Times are milliseconds since the Unix epoch.\n",
        &report.workspace.project_id.as_str()[..16],
        report.observed_at
    );
    if let Some(pair) = &report.worktrees {
        writeln!(output,"Linked Git checkouts · selected {} · baseline {} in project {}. Snapshot numbers are local to each project.",
            &pair.subject.as_str()[..16],&pair.baseline.as_str()[..16],&pair.baseline_project.as_str()[..16]).unwrap();
    }
    cite_run(&mut output, "Selected run", &report.subject);
    let explanation = match report.lead {
        Lead::Denied => "The runtime reported a denial. The responsible policy is unknown.",
        Lead::NonZeroExit => {
            "The runtime reported a nonzero exit. The failing component is unknown."
        }
        Lead::FailedTool => "The runtime reported a failed tool. Its cause is unknown.",
        Lead::Error => "The runtime reported an error. A separate terminal result may exist.",
        Lead::FailedRun => {
            "The runtime reported failure. No specific cause follows from that result alone."
        }
    };
    writeln!(
        output,
        "{explanation} [event {}]",
        &report.subject.focus().evidence.as_str()[..16]
    )
    .unwrap();
    if let Some(baseline) = &report.baseline {
        cite_run(&mut output, "Selected baseline", baseline);
        let alignment = match report.alignment {
            Some(Match::SameCategory) => "Matching command category",
            Some(Match::SameTool) => "Matching tool class",
            _ => "Terminal result only",
        };
        writeln!(
            output,
            "{alignment} [events {} and {}]. Task and command identity are unverified.",
            &baseline.focus().evidence.as_str()[..16],
            &report.subject.focus().evidence.as_str()[..16]
        )
        .unwrap();
        if let Some(diff) = &report.comparison {
            let first = baseline.focus().snapshot_id.unwrap();
            let last = report.subject.focus().snapshot_id.unwrap();
            let pair = if let Some(link) = &report.worktrees {
                format!(
                    "[baseline {} #{first} and selected {} #{last}]",
                    &link.baseline.as_str()[..12],
                    &link.subject.as_str()[..12]
                )
            } else {
                format!("[snapshots #{first} and #{last}]")
            };
            writeln!(output, "\nSnapshot comparison {pair}").unwrap();
            writeln!(output, "Skill changes · {} {pair}", diff.changes.len()).unwrap();
            let count = |n: Option<usize>| {
                n.map(|v| v.to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            };
            writeln!(
                output,
                "Claude Code permission rule changes · {} {pair}",
                count(diff.permission_changes.as_ref().map(Vec::len))
            )
            .unwrap();
            writeln!(
                output,
                "Configuration changes · {} {pair}",
                count(diff.configuration_changes.as_ref().map(Vec::len))
            )
            .unwrap();
            if let (Some(rules), Some(facts)) =
                (&diff.permission_changes, &diff.configuration_changes)
            {
                let wider = rules.iter().filter(|c| c.review_expansion).count()
                    + facts.iter().filter(|c| c.review_expansion).count();
                writeln!(output, "Possible expansions to review · {wider} {pair}").unwrap();
                for rule in rules.iter().take(6) {
                    writeln!(
                        output,
                        "{} {:?} rule · {:?} [rule {}] {pair}",
                        if rule.added { "Added" } else { "Removed" },
                        rule.rule.policy,
                        rule.rule.tool,
                        &rule.rule.id.as_str()[..12]
                    )
                    .unwrap();
                }
                for fact in facts
                    .iter()
                    .filter(|c| {
                        !matches!(
                            c.after.as_ref().or(c.before.as_ref()).map(|f| &f.detail),
                            Some(Detail::File)
                        )
                    })
                    .take(6)
                {
                    if let Some(source) = fact.after.as_ref().or(fact.before.as_ref()) {
                        writeln!(
                            output,
                            "{} · {} → {} [source {}] {pair}",
                            source.runtime.integration().name,
                            setting(fact.before.as_ref()),
                            setting(fact.after.as_ref()),
                            &fact.id.as_str()[..12]
                        )
                        .unwrap();
                    }
                }
            }
            if diff.incomplete {
                writeln!(output, "Some sources were incomplete {pair}.").unwrap();
            }
        } else if report.worktrees.is_some() {
            output.push_str("\nConfiguration comparison unavailable. Both events need retained worktree snapshots saved in their original checkouts.\n");
        } else {
            output.push_str("\nConfiguration comparison unavailable. Both selected events need saved snapshots.\n");
        }
    } else {
        output.push_str("\nNo baseline selected.\n");
    }
    output.push_str("\nUnresolved questions\nWhich settings were loaded? Were the inputs, dependencies, environment and permissions comparable? A configuration difference may be unrelated. Review the cited steps and verify the next run independently.\n");
    output
}
