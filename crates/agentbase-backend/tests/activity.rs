use agentbase_backend::{
    activity::{Adapter, AdapterError, Event, Kind, Outcome, Status, Tool, summarize},
    model::{SessionId, Workspace},
    registry::Runtime,
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

fn workspace() -> Workspace {
    Workspace::new(
        Path::new("/private/test-project"),
        Some(Path::new("/private/tree")),
    )
}

fn events(name: &str) -> Vec<Event> {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/runtime-events.json")).unwrap();
    let run = fixture["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["case"] == name)
        .unwrap();
    let runtime = if run["runtime"] == "codex" {
        Runtime::Codex
    } else {
        Runtime::ClaudeCode
    };
    let mut adapter = Adapter::new(runtime, workspace()).unwrap();
    let mut events = vec![];
    for (i, row) in run["records"].as_array().unwrap().iter().enumerate() {
        events.extend(
            adapter
                .ingest(&serde_json::to_vec(row).unwrap(), 100 + i as u64)
                .unwrap(),
        );
    }
    assert!(adapter.finish(200).is_none());
    events
}

#[test]
fn eight_offline_cli_runs_keep_turn_and_tool_outcomes_separate() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/runtime-events.json")).unwrap();
    let mut seen = BTreeSet::<SessionId>::new();
    for run in fixture["runs"].as_array().unwrap() {
        let case = run["case"].as_str().unwrap();
        let events = events(case);
        let summary = summarize(&events, 120_000).unwrap();
        assert!(seen.insert(summary.session.id.clone()));
        assert_eq!(
            summary.status,
            if run["exit"] == 0 {
                Status::Completed
            } else {
                Status::Failed
            }
        );
        assert_eq!(summary.gaps, 0);
        assert_eq!(
            summary.failed_tools,
            usize::from(case.contains("fail") || case == "codex-repeat")
        );
        assert!(
            events
                .iter()
                .all(|e| e.version == 1 && e.source_at.is_none())
        );
        if case != "codex-ok" {
            let start = events.iter().find(|e| e.kind == Kind::ToolStarted).unwrap();
            let result = events.iter().find(|e| e.kind == Kind::ToolResult).unwrap();
            assert_eq!(start.invocation_id, result.invocation_id);
            assert_eq!(start.tool, result.tool);
            assert_eq!(
                result.tool,
                Some(if case.starts_with("codex") {
                    Tool::Shell
                } else {
                    Tool::Read
                })
            );
        }
        let serialized = serde_json::to_string(&events).unwrap();
        assert!(!serialized.contains(case));
        assert!(!serialized.contains("private"));
    }
    assert_eq!(seen.len(), 8);
}

#[test]
fn late_duplicates_offline_interval_reconnect_and_conflict() {
    let e = events("claude-fail");
    let mut duplicate = e[1].clone();
    duplicate.received_at = 70_000;
    let stale = summarize([&e[1], &duplicate, &e[0]], 70_010).unwrap();
    assert_eq!(stale.events, 2);
    assert!(stale.stale);
    assert_eq!(stale.status, Status::Unknown);
    let gap = summarize([&e[3], &e[1], &e[0]], 210).unwrap();
    assert_eq!(gap.status, Status::Failed);
    assert_eq!(gap.gaps, 1);
    let full = summarize(e.iter().rev().chain(&e), 210).unwrap();
    assert_eq!(full.gaps, 0);
    assert_eq!(full.failed_tools, 1);
    assert_eq!(full.events, 4);
    duplicate.outcome = Outcome::Denied;
    let conflict = summarize(e.iter().chain([&duplicate]), 210).unwrap();
    assert!(conflict.conflict);
    assert_eq!(conflict.status, Status::Unknown);
}

#[test]
fn malformed_input_and_session_switch_never_leak_contents_or_invent_success() {
    let mut adapter = Adapter::new(Runtime::Codex, workspace()).unwrap();
    assert_eq!(adapter.ingest(b"{}", 0).unwrap_err(), AdapterError::Invalid);
    assert!(adapter.ingest(br#"{"type":"turn.started"}"#, 1).is_err());
    let mut stream = adapter
        .ingest(
            br#"{"type":"thread.started","thread_id":"secret-thread"}"#,
            2,
        )
        .unwrap();
    assert_eq!(
        adapter
            .ingest(
                br#"{"type":"thread.started","thread_id":"secret-other"}"#,
                3
            )
            .unwrap_err(),
        AdapterError::MixedSessions
    );
    stream.extend(adapter.ingest(&vec![b'a'; 1024 * 1024 + 1], 4).unwrap());
    stream.extend(adapter.ingest(br#"{"type":"item.completed","item":{"type":"command_execution","id":"secret-id","command":"secret-command","aggregated_output":"secret-output","status":"failed","exit_code":7}}"#, 5).unwrap());
    stream.extend(adapter.ingest(b"secret-broken", 6).unwrap());
    stream.extend(adapter.finish(7));
    assert_eq!(stream[2].exit_code, Some(7));
    assert!(adapter.finish(8).is_none());
    let summary = summarize(&stream, 9).unwrap();
    assert_eq!(summary.gaps, 3);
    assert!(summary.disconnected);
    assert_eq!(summary.status, Status::Unknown);
    assert!(!serde_json::to_string(&stream).unwrap().contains("secret"));
}

#[test]
fn project_scope_explicit_session_and_numeric_usage_only() {
    let mut adapter = Adapter::new(Runtime::ClaudeCode, workspace()).unwrap();
    let row = |v: Value| serde_json::to_vec(&v).unwrap();
    adapter
        .ingest(
            &row(json!({"type":"system","subtype":"init","session_id":"a"})),
            0,
        )
        .unwrap();
    assert_eq!(
        adapter
            .ingest(&row(json!({"type":"result","session_id":"b"})), 1)
            .unwrap_err(),
        AdapterError::MixedSessions
    );
    let result = adapter
        .ingest(
            &row(json!({"type":"result","session_id":"a","is_error":false,
        "subtype":"success","result":"PRIVATE","total_cost_usd":0.123,"duration_ms":42,
        "usage":{"input_tokens":7,"output_tokens":20,"other":"PRIVATE"}})),
            2,
        )
        .unwrap();
    assert_eq!(result[0].duration_ms, Some(42));
    let usage = result[0].usage.as_ref().unwrap();
    assert_eq!(usage.cost_micros_usd, Some(123_000));
    assert_eq!(usage.output_tokens, Some(20));
    assert!(!serde_json::to_string(&result).unwrap().contains("PRIVATE"));
    assert!(Adapter::new(Runtime::Opencode, workspace()).is_err());
}
