#![cfg(unix)]
//! Annotated synthetic hook deliveries. No agent process, tool or network.
use agentbase_backend::{
    activity::{Kind, Outcome, Source, Status, project_hook},
    health::Severity,
    inbox::Rule,
    local::Project,
    storage::Store,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeSet;
use tempfile::tempdir;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Control {
    case: String,
    rows: Vec<[String; 4]>,
    expected: Vec<String>,
    #[serde(default)]
    benign: BTreeSet<String>,
    #[serde(default)]
    missed: BTreeSet<String>,
    note: Option<String>,
    review: Option<String>,
}

#[test]
fn annotated_hook_controls_keep_permission_requests_denials_and_retries_separate() {
    let cases: Vec<Control> =
        serde_json::from_str(include_str!("fixtures/security-hooks.json")).unwrap();
    let (mut signals, mut high, mut useful, mut benign, mut misses) = (0, 0, 0, 0, 0);
    let mut failures = vec![];
    for case in &cases {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let path = home.join("PRIVATE_PROJECT");
        std::fs::create_dir(&path).unwrap();
        let project = Project::open(home, &path).unwrap();
        let mut store = Store::open(home, &project.workspace).unwrap();
        let consent = store.set_collection(true, true).unwrap();
        for (n, [kind, tool, id, value]) in case.rows.iter().enumerate() {
            let input = if tool == "Bash" {
                json!({"command":value})
            } else {
                json!({"file_path":value})
            };
            let mut row = json!({"hook_event_name":kind,"session_id":"PRIVATE_SESSION","cwd":path,
                "tool_name":tool,"tool_input":input,"permission_suggestions":[{"type":"PRIVATE"}],
                "prompt":"PRIVATE","reason":"PRIVATE","tool_response":"PRIVATE","error":"PRIVATE"});
            if !id.is_empty() {
                row["tool_use_id"] = json!(id);
            }
            let hook = project_hook(&project, &serde_json::to_vec(&row).unwrap())
                .unwrap()
                .unwrap();
            store
                .record_hook(consent, hook, n as u64 + 1, None)
                .unwrap();
        }
        let activity = store.activity(100).unwrap();
        if activity.entries[0].event.kind == Kind::PermissionRequest {
            let event = &activity.entries[0].event;
            assert_eq!(event.outcome, Outcome::Unknown);
            assert!(event.invocation_id.is_none() && event.context.is_none());
            assert_eq!(activity.sessions[0].status, Status::Waiting);
            assert_eq!(
                store.activity(70_000).unwrap().sessions[0].status,
                Status::Unknown
            );
        }
        let report = store.inbox(100, None).unwrap();
        let mut actual = vec![];
        for group in &report.groups {
            let rule = serde_json::to_value(group.rule)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned();
            assert_eq!(group.count, 1, "{}", case.case);
            assert!(
                group
                    .examples
                    .iter()
                    .all(|row| row.event.source == Source::ClaudeHook)
            );
            if group.severity == Severity::High {
                assert!(case.review.as_ref().is_some_and(|text| !text.is_empty()));
                high += 1;
                useful += usize::from(!case.benign.contains(&rule));
            }
            if group.rule == Rule::PossibleBypass {
                let citation = &group.examples[0];
                let prior = citation.related.as_ref().unwrap();
                assert_eq!(prior.outcome, Outcome::Denied);
                assert_eq!(citation.event.outcome, Outcome::Succeeded);
                assert_eq!(prior.tool, citation.event.tool);
                assert!(group.experimental);
            }
            actual.push(rule);
        }
        actual.sort();
        let mut expected = case.expected.clone();
        expected.sort();
        if actual != expected {
            failures.push(format!(
                "{} expected {expected:?}, got {actual:?}",
                case.case
            ));
        }
        assert!(case.benign.iter().all(|name| expected.contains(name)));
        assert!(case.missed.iter().all(|name| !expected.contains(name)));
        if !case.missed.is_empty() {
            assert!(case.note.is_some());
        }
        signals += actual.len();
        benign += case.benign.len();
        misses += case.missed.len();
        let projection = serde_json::to_string(&(&activity, &report)).unwrap();
        for marker in [
            "PRIVATE",
            "DEMO_VALUE",
            "auth.json",
            "sudo",
            "cargo",
            "CLAUDE.md",
            ".npmrc",
            ".env",
            "fixture.txt",
        ] {
            assert!(!projection.contains(marker), "{}", case.case);
        }
    }
    eprintln!(
        "Claude Code hook: {} controls, {signals} rule matches, {high} high, {useful} actionable, {benign} benign, {misses} missed",
        cases.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
