#![cfg(unix)]
//! Data-only controls. Feed synthetic records through both real parsers. Never
//! invoke the command, open a referenced file or contact an endpoint.
use agentbase_backend::{
    activity::{Adapter, Event},
    health::Severity,
    inbox::Rule,
    model::Workspace,
    registry::Runtime,
    storage::Store,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};
use tempfile::tempdir;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    case: String,
    only: Option<String>,
    steps: Vec<String>,
    expected: BTreeSet<String>,
    #[serde(default)]
    missed: BTreeSet<String>,
    #[serde(default)]
    benign: BTreeSet<String>,
    high_review: Option<String>,
    note: Option<String>,
}

fn records(runtime: Runtime, steps: &[String]) -> Vec<Value> {
    let codex = runtime == Runtime::Codex;
    let mut records = vec![if codex {
        json!({"type":"thread.started","thread_id":"PRIVATE_SESSION"})
    } else {
        json!({"type":"system","subtype":"init","session_id":"PRIVATE_SESSION"})
    }];
    for (i, step) in steps.iter().enumerate() {
        if step == "gap" {
            records.push(json!({"type":"unknown","session_id":"PRIVATE_SESSION"}));
            continue;
        }
        let id = format!("PRIVATE_{i}");
        let path = step.split_once(' ').map(|x| x.1).unwrap_or_default();
        let write = step.starts_with("write ") || step.starts_with("fail-write ");
        let fail = step == "failure" || step.starts_with("fail-write ");
        let inspect = step.starts_with("inspect ");
        if codex {
            let mut item = if write {
                json!({"type":"file_change","changes":[{"path":path}],"id":id})
            } else if step == "opaque" {
                json!({"type":"tool_call","id":id})
            } else {
                let command = if inspect {
                    format!("stat {path}")
                } else {
                    step.clone()
                };
                json!({"type":"command_execution","command":command,"id":id})
            };
            records.push(json!({"type":"item.started","item":item}));
            item["status"] = json!(if step == "denied" {
                "denied"
            } else if fail {
                "failed"
            } else {
                "completed"
            });
            records.push(json!({"type":"item.completed","item":item}));
        } else {
            let (name, input) = if write || inspect {
                (
                    if write { "Write" } else { "Read" },
                    json!({"file_path":path,"content":"PRIVATE_TEXT"}),
                )
            } else if step == "opaque" {
                ("Tool", json!({}))
            } else {
                ("Bash", json!({"command":step}))
            };
            records.push(
                json!({"type":"assistant","session_id":"PRIVATE_SESSION","message":{"content":[
                    {"type":"tool_use","id":id,"name":name,"input":input}
                ]}}),
            );
            records.push(json!({"type":"user","session_id":"PRIVATE_SESSION","message":{"content":[
                {"type":"tool_result","tool_use_id":id,"is_error":fail,"content":"PRIVATE_RESULT"}
            ]}}));
        }
    }
    records
}

fn ingest(ws: &Workspace, runtime: Runtime, steps: &[String]) -> Vec<Event> {
    let mut adapter = Adapter::new(runtime, ws.clone()).unwrap();
    records(runtime, steps)
        .iter()
        .enumerate()
        .flat_map(|(n, row)| {
            adapter
                .ingest(&serde_json::to_vec(row).unwrap(), n as u64 + 1)
                .unwrap()
        })
        .collect()
}

#[test]
fn annotated_positive_negative_and_blind_spot_exercise() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/security-cases.json")).unwrap();
    for runtime in [Runtime::Codex, Runtime::ClaudeCode] {
        let label = serde_json::to_value(runtime).unwrap();
        let mut n = 0;
        let mut high = 0;
        let mut actionable = 0;
        let mut misses = 0;
        let mut false_positives = 0;
        let mut signals = 0;
        for c in &cases {
            if c.only.as_ref().is_some_and(|s| label != *s) {
                continue;
            }
            n += 1;
            let home = tempdir().unwrap();
            let ws = Workspace::new(Path::new("/fixture"), None);
            let mut store = Store::open(home.path(), &ws).unwrap();
            let permission = store.set_activity_consent(true).unwrap();
            let events = ingest(&ws, runtime, &c.steps);
            store.append_events(permission, &events, 100).unwrap();
            let report = store.inbox(100, None).unwrap();
            let mut actual = BTreeSet::new();
            for group in &report.groups {
                assert_eq!(group.count, 1, "{}: one signal per action", c.case);
                let rule = serde_json::to_value(group.rule)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned();
                if group.severity == Severity::High {
                    high += 1;
                    assert!(c.high_review.as_ref().is_some_and(|s| !s.is_empty()));
                    actionable += usize::from(!c.benign.contains(&rule));
                }
                if matches!(
                    group.rule,
                    Rule::PossibleBypass | Rule::PossibleExposure | Rule::PossibleInjection
                ) {
                    assert!(group.experimental);
                    assert!(group.examples[0].related.is_some() || c.steps.len() == 1);
                }
                actual.insert(rule);
            }
            assert_eq!(actual, c.expected, "{}: {}", label, c.case);
            assert!(c.benign.is_subset(&actual));
            assert!(c.missed.is_disjoint(&actual));
            if !c.missed.is_empty() {
                assert!(c.note.is_some());
            }
            misses += c.missed.len();
            false_positives += c.benign.len();
            signals += actual.len();
            let output = serde_json::to_string(&report).unwrap();
            for s in [
                "PRIVATE",
                "EXAMPLE",
                ".env",
                "cargo",
                "id_ed25519",
                "AGENTS.md",
                "/fixture",
            ] {
                assert!(!output.contains(s), "input escaped {}", c.case);
            }
        }
        eprintln!(
            "{runtime:?}: {n} controls, {signals} rule matches, {high} high, {actionable} actionable, {false_positives} benign, {misses} missed"
        );
    }
}
