#![cfg(unix)]

use agentbase_backend::{
    activity::{Adapter, Command, Event, Status},
    configuration::capture,
    inventory::scan,
    investigation::{Lead, Match, Selection},
    local::Project,
    registry::Runtime,
    storage::{Store, StoreError},
};
use serde_json::json;
use std::fs;
use tempfile::tempdir;

fn stream(project: &Project, id: &str, at: u64, status: &str) -> Vec<Event> {
    let mut adapter = Adapter::new(Runtime::Codex, project.workspace.clone()).unwrap();
    [
        json!({"type":"thread.started","thread_id":id}),
        json!({"type":"item.started","item":{"type":"command_execution","id":"PRIVATE","command":"/bin/bash -lc 'npm test PRIVATE_TARGET'"}}),
        json!({"type":"item.completed","item":{"type":"command_execution","id":"PRIVATE","status":status,"exit_code":if status=="completed"{0}else{7},"aggregated_output":"PRIVATE_OUTPUT"}}),
        json!({"type":if status=="completed" {"turn.completed"}else{"turn.failed"}})
    ].iter().enumerate().flat_map(|(i,row)|adapter.ingest(&serde_json::to_vec(row).unwrap(),at+i as u64).unwrap()).collect()
}

#[test]
fn compares_outcome_snapshots_and_cites_only_retained_evidence() {
    let home = tempdir().unwrap();
    let root = home.path().join("PRIVATE_PROJECT");
    fs::create_dir_all(root.join(".claude")).unwrap();
    let project = Project::open(home.path(), &root).unwrap();
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    let consent = store.set_activity_consent(true).unwrap();
    let mut save = |at, policy| {
        fs::write(
            root.join(".claude/settings.json"),
            format!(r#"{{"permissions":{{"{policy}":["Bash(PRIVATE_PATTERN)"]}}}}"#),
        )
        .unwrap();
        let mut snapshot = capture(&project, home.path(), &scan(&project).unwrap()).unwrap();
        snapshot.observed_at = at;
        store.save(&snapshot).unwrap();
    };
    save(99, "allow");
    save(198, "deny");
    save(203, "ask");
    let ok = stream(&project, "PRIVATE_OK", 100, "completed");
    let failed = stream(&project, "PRIVATE_FAIL", 200, "denied");
    store.append_events(consent, &ok, 300).unwrap();
    store.append_events(consent, &failed, 300).unwrap();
    let mut selection = Selection {
        subject: failed[0].session.id.clone(),
        baseline: Some(ok[0].session.id.clone()),
        focus: None,
    };
    let report = store.investigate(&selection, 300).unwrap();
    assert_eq!(report.lead, Lead::Denied);
    assert_eq!(report.alignment, Some(Match::SameCategory));
    assert_eq!(report.subject.snapshots, 2);
    assert_eq!(report.subject.focus().snapshot_id, Some(2));
    assert_eq!(
        report.subject.focus().invocation_start.as_ref(),
        Some(&failed[1].evidence)
    );
    assert_eq!(report.subject.focus().command, Some(Command::Test));
    assert_eq!(
        report.baseline.as_ref().unwrap().focus().snapshot_id,
        Some(1)
    );
    let diff = report.comparison.as_ref().unwrap();
    assert_eq!((diff.before_at, diff.after_at), (99, 198));
    let rules = diff.permission_changes.as_ref().unwrap();
    assert_eq!(rules.len(), 2);
    assert!(rules.iter().all(|c| !c.review_expansion));
    let reference = |e: &Event| e.evidence.as_str()[..16].to_owned();
    let mut text = report.summary.clone();
    for (name, rows) in [("ok", &ok), ("failed", &failed)] {
        text = text.replace(&rows[0].session.id.as_str()[..16], name);
        for (i, row) in rows.iter().enumerate() {
            text = text.replace(&reference(row), &format!("{name}-{}", i + 1));
        }
    }
    text = text.replace(&project.workspace.project_id.as_str()[..16], "project");
    text = text.replace(&rules[0].rule.id.as_str()[..12], "shell");
    assert_eq!(text, include_str!("fixtures/investigation.txt"));
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    selection.focus = Some(failed[3].evidence.clone());
    let terminal = store.investigate(&selection, 300).unwrap();
    assert_eq!(terminal.lead, Lead::FailedRun);
    assert_eq!(terminal.subject.focus().snapshot_id, Some(3));
    assert_eq!(terminal.alignment, Some(Match::EndOnly));
    selection.focus = None;
    store.purge_history(1).unwrap();
    let missing = store.investigate(&selection, 300).unwrap();
    assert!(missing.comparison.is_none());
    assert!(
        missing
            .summary
            .contains("Configuration comparison unavailable")
    );
    store.purge_activity(8).unwrap();
    assert!(matches!(
        store.investigate(&selection, 300),
        Err(StoreError::Missing)
    ));
}

#[test]
fn tool_failure_in_a_completed_run_and_an_unrelated_change_are_distinct() {
    let home = tempdir().unwrap();
    let root = home.path().join("example");
    fs::create_dir_all(root.join(".claude")).unwrap();
    let project = Project::open(home.path(), &root).unwrap();
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    let consent = store.set_collection(true, true).unwrap();
    for (time, spinner) in [(90, true), (190, false)] {
        fs::write(
            root.join(".claude/settings.json"),
            format!(r#"{{"spinnerTipsEnabled":{spinner}}}"#),
        )
        .unwrap();
        let mut snapshot = capture(&project, home.path(), &scan(&project).unwrap()).unwrap();
        snapshot.observed_at = time;
        store.save(&snapshot).unwrap();
    }
    let ok = stream(&project, "ok", 100, "completed");
    let mut failed = stream(&project, "failed", 200, "failed");
    failed[3].outcome = ok[3].outcome;
    for e in &mut failed {
        e.session.parent_id = Some(ok[0].session.id.clone());
    }
    let mut selection = Selection {
        subject: failed[0].session.id.clone(),
        baseline: Some(ok[0].session.id.clone()),
        focus: None,
    };
    store.append_events(consent, &ok, 300).unwrap();
    store.append_events(consent, &failed[1..], 300).unwrap();
    let report = store.investigate(&selection, 300).unwrap();
    assert_eq!(report.subject.status, Status::Completed);
    assert_eq!(report.subject.failed_tools, 1);
    assert_eq!(report.subject.gaps, 1);
    assert_eq!(report.subject.parent, selection.baseline);
    assert_eq!(
        report.baseline.as_ref().unwrap().children,
        [selection.subject.clone()]
    );
    assert_eq!(report.lead, Lead::NonZeroExit);
    let changes = report.comparison.unwrap().configuration_changes.unwrap();
    assert_eq!(changes.len(), 2);
    assert!(changes.iter().all(|c| !c.review_expansion && !c.executable));
    assert!(report.summary.contains("may be unrelated"));
    selection.focus = Some(ok[1].evidence.clone());
    assert!(matches!(
        store.investigate(&selection, 300),
        Err(StoreError::Ineligible)
    ));
    selection.focus = None;
    selection.baseline = Some(selection.subject.clone());
    assert!(matches!(
        store.investigate(&selection, 300),
        Err(StoreError::Ineligible)
    ));
    selection.baseline = None;
    assert!(
        store
            .investigate(&selection, 300)
            .unwrap()
            .baseline
            .is_none()
    );
    let mut conflict = failed[2].clone();
    conflict.exit_code = Some(1);
    store.append_events(consent, &[conflict], 300).unwrap();
    assert!(matches!(
        store.investigate(&selection, 300),
        Err(StoreError::Ineligible)
    ));
}

#[test]
fn older_collection_permission_does_not_authorize_input_classification() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir().unwrap();
    let workspace = agentbase_backend::model::Workspace::new(home.path(), None);
    let dir = agentbase_backend::storage::private_dir(
        home.path(),
        &[
            ".skillhub",
            "agentbase",
            workspace.resource("storage/v1").as_str(),
        ],
    )
    .unwrap();
    let db = dir.join("history.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    fs::set_permissions(db, fs::Permissions::from_mode(0o600)).unwrap();
    conn.execute_batch(include_str!("../src/schema/001.sql"))
        .unwrap();
    conn.execute_batch(include_str!("../src/schema/002.sql"))
        .unwrap();
    conn.execute_batch("UPDATE activity_consent SET enabled=1")
        .unwrap();
    drop(conn);
    let store = Store::open(home.path(), &workspace).unwrap();
    assert!(matches!(
        store.activity_permission(),
        Err(StoreError::ConsentRequired)
    ));
}
