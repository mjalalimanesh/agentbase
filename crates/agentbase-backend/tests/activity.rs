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

#[cfg(unix)]
mod storage {
    use super::*;
    use agentbase_backend::{
        activity::{MAX_EVENTS, RETENTION_MS},
        storage::{Store, StoreError},
    };
    use tempfile::tempdir;

    #[test]
    fn restart_replay_expiry_revocation_and_deletion() {
        let home = tempdir().unwrap();
        let home = home.path();
        let ws = workspace();
        let stream = events("codex-repeat");
        let mut store = Store::open(home, &ws).unwrap();
        assert!(matches!(
            store.activity_permission(),
            Err(StoreError::ConsentRequired)
        ));
        let permission = store.set_activity_consent(true).unwrap();
        assert_eq!(
            store.append_events(permission, &stream[..2], 120).unwrap(),
            2
        );
        drop(store);
        let mut store = Store::open(home, &ws).unwrap();
        assert!(store.activity(90_000).unwrap().sessions[0].stale);
        let mut replay = stream.clone();
        for e in &mut replay {
            e.received_at += 90_000;
        }
        assert_eq!(
            store.append_events(permission, &replay, 91_000).unwrap(),
            stream.len() - 2
        );
        let view = store.activity(92_000).unwrap();
        assert_eq!(view.sessions[0].status, Status::Completed);
        assert_eq!(view.entries.last().unwrap().event.received_at, 100);
        let cutoff = view.entries[0].id;
        let incoming = events("claude-fail");
        store
            .append_events(permission, &incoming[..1], 93_000)
            .unwrap();
        assert_eq!(store.purge_activity(cutoff).unwrap(), stream.len());
        assert_eq!(store.activity(200).unwrap().entries.len(), 1);
        store.set_activity_consent(false).unwrap();
        store.set_activity_consent(true).unwrap();
        assert!(matches!(
            store.append_events(permission, &incoming, 500),
            Err(StoreError::ConsentRequired)
        ));
        assert!(store.activity(300).unwrap().sessions[0].disconnected);
        assert!(
            store
                .activity(RETENTION_MS + 501)
                .unwrap()
                .entries
                .is_empty()
        );
    }

    #[test]
    fn delayed_terminal_replaces_disconnect_but_conflicting_outcomes_stay_unknown() {
        let home = tempdir().unwrap();
        let mut store = Store::open(home.path(), &workspace()).unwrap();
        let consent = store.set_activity_consent(true).unwrap();
        let full = events("claude-ok");
        let mut early = full.clone();
        early[3].kind = Kind::Disconnected;
        early[3].outcome = Outcome::Unknown;
        store.append_events(consent, &early, 300).unwrap();
        assert!(store.activity(300).unwrap().sessions[0].disconnected);
        store.append_events(consent, &full, 400).unwrap();
        let resumed = store.activity(400).unwrap();
        assert_eq!(resumed.sessions[0].status, Status::Completed);
        assert_eq!(resumed.entries.len(), 4);
        early[3].kind = Kind::Ended;
        early[3].outcome = Outcome::Failed;
        store.append_events(consent, &early, 500).unwrap();
        let conflict = store.activity(500).unwrap();
        assert!(conflict.sessions[0].conflict);
        assert_eq!(conflict.sessions[0].status, Status::Unknown);
    }

    #[test]
    fn cap_count_reject_cross_project_and_drop_sensitive_values_before_sqlite() {
        let home = tempdir().unwrap();
        let ws = workspace();
        let mut store = Store::open(home.path(), &ws).unwrap();
        let consent = store.set_activity_consent(true).unwrap();
        let mut adapter = Adapter::new(Runtime::Codex, ws.clone()).unwrap();
        let mut rows = adapter
            .ingest(br#"{"type":"thread.started","thread_id":"PRIVATE-1"}"#, 0)
            .unwrap();
        for i in 1..=MAX_EVENTS {
            rows.extend(
                adapter
                    .ingest(br#"{"type":"error","message":"PRIVATE-2"}"#, i as u64)
                    .unwrap(),
            );
        }
        store
            .append_events(consent, &rows, MAX_EVENTS as u64)
            .unwrap();
        let retained = store.activity(MAX_EVENTS as u64).unwrap();
        assert_eq!(retained.entries.len(), MAX_EVENTS);
        assert_eq!(retained.sessions[0].gaps, 1);
        let mut foreign = events("claude-ok");
        foreign[1].session.workspace = Workspace::new(Path::new("/foreign"), None);
        assert!(matches!(
            store.append_events(consent, &foreign, 5000),
            Err(StoreError::WrongWorkspace)
        ));
        assert_eq!(store.activity(5000).unwrap().sessions.len(), 1);
        let db = home
            .path()
            .join(".skillhub/agentbase")
            .join(ws.resource("storage/v1").as_str())
            .join("history.sqlite3");
        let raw = std::fs::read(db).unwrap();
        assert!(!raw.windows(7).any(|window| window == b"PRIVATE"));
    }

    #[test]
    fn upgrade_snapshot_only_database_and_link_nearest_earlier_observation() {
        let home = tempdir().unwrap();
        let ws = workspace();
        let dir = agentbase_backend::storage::private_dir(
            home.path(),
            &[".skillhub", "agentbase", ws.resource("storage/v1").as_str()],
        )
        .unwrap();
        let db = dir.join("history.sqlite3");
        let conn = rusqlite::Connection::open(&db).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(db, std::fs::Permissions::from_mode(0o600)).unwrap();
        conn.execute_batch(include_str!("../src/schema/001.sql"))
            .unwrap();
        conn.execute_batch(
            "INSERT INTO snapshots(observed_at,resources,incomplete,payload) VALUES
            (99,0,0,'{}'),(102,0,0,'{}'),(105,0,0,'{}')",
        )
        .unwrap();
        drop(conn);
        let mut store = Store::open(home.path(), &ws).unwrap();
        assert_eq!(store.list(300).unwrap().len(), 3);
        let permission = store.set_activity_consent(true).unwrap();
        store
            .append_events(permission, &events("claude-ok"), 300)
            .unwrap();
        let linked = store.activity(300).unwrap();
        assert_eq!(linked.entries[3].snapshot_id, Some(1));
        assert_eq!(linked.entries[0].snapshot_id, Some(2));
        assert_eq!(linked.entries[0].snapshot_at, Some(102));
        store.purge_history(1).unwrap();
        let view = store.activity(300).unwrap();
        assert_eq!(view.entries[3].snapshot_id, None);
        assert_eq!(view.entries[0].snapshot_id, Some(2));
    }
}
