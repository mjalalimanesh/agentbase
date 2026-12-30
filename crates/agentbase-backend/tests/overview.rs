#![cfg(unix)]
use agentbase_backend::{
    activity::{Adapter, Command, Event, Group, Kind, Status, observe_origin, overview},
    investigation::{Lead, Selection},
    local::Project,
    registry::Runtime,
    storage::{Store, StoreError},
};
use serde_json::json;
use std::fs;
use tempfile::tempdir;

fn run(project: &Project, id: usize, at: u64, kind: &str) -> Vec<Event> {
    let mut adapter = Adapter::new(Runtime::Codex, project.workspace.clone()).unwrap();
    let mut rows = vec![json!({"type":"thread.started","thread_id":format!("PRIVATE_{id}")})];
    if kind == "error" {
        rows.push(json!({"type":"error","message":"PRIVATE_ERROR"}));
    } else {
        rows.extend([
            json!({"type":"item.started","item":{"id":"id","type":"command_execution","command":"npm test PRIVATE_TARGET"}}),
            json!({"type":"item.completed","item":{"id":"id","type":"command_execution","status":"completed","exit_code":0}}),
        ]);
    }
    if kind != "running" {
        rows.push(json!({"type":"turn.completed"}));
    }
    rows.into_iter()
        .enumerate()
        .flat_map(|(i, row)| {
            adapter
                .ingest(&serde_json::to_vec(&row).unwrap(), at + i as u64)
                .unwrap()
        })
        .collect()
}

#[test]
fn each_filter_has_an_independent_window_and_omits_origin_and_sensitive_values() {
    let home = tempdir().unwrap();
    let path = home.path().join("fixture");
    fs::create_dir_all(path.join(".git")).unwrap();
    fs::write(path.join(".git/HEAD"), "ref: refs/heads/PRIVATE_BRANCH").unwrap();
    let project = Project::open(home.path(), &path).unwrap();
    let view = |now| overview(home.path(), &project, now).unwrap();
    assert_eq!(view(1).total, 0);
    assert!(
        Store::existing(home.path(), &project.workspace)
            .unwrap()
            .is_none()
    );
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    let consent = store.set_collection(true, true).unwrap();
    let origin = observe_origin(&project, None);
    assert!(origin.branch.is_some());
    for (batch, kind) in ["running", "error", "done"].into_iter().enumerate() {
        for i in 0..22 {
            let index = batch * 22 + i;
            let rows = run(&project, index, 10 * index as u64, kind);
            store
                .append_observation(consent, &rows, 700, Some(&origin))
                .unwrap();
        }
    }
    let data = view(700);
    assert_eq!((data.total, data.running, data.attention), (66, 22, 22));
    assert_eq!(data.sessions.len(), 60);
    let size = serde_json::to_vec(&data).unwrap().len();
    // Leave headroom under the worker cap even at 200 projects.
    assert!(200 * size < 14 * 1024 * 1024, "{size}");
    for (i, group) in [Group::Recent, Group::Attention, Group::Running]
        .iter()
        .enumerate()
    {
        let rows: Vec<_> = data
            .sessions
            .iter()
            .filter(|r| r.groups.contains(group))
            .collect();
        assert_eq!(rows.len(), 20);
        assert_eq!(rows[0].state.last_at, [653, 432, 212][i]);
        assert!(
            rows.windows(2)
                .all(|pair| pair[0].state.last_at > pair[1].state.last_at)
        );
        assert!(rows.iter().all(|r| r.state.origin.is_none()));
        let action = rows[0].action.as_ref().unwrap();
        if *group == Group::Attention {
            assert_eq!(rows[0].state.status, Status::Completed);
            assert_eq!(rows[0].state.errors, 1);
            assert_eq!(action.kind, Kind::Error);
            assert_eq!(action.tool, None);
        } else {
            assert_eq!(action.kind, Kind::ToolResult);
            assert_eq!(action.command, Some(Command::Test));
            assert_eq!(action.sequence, 3);
            assert_eq!(action.exit_code, Some(0));
            assert!(action.command_source.is_some());
        }
    }
    let json = serde_json::to_string(&data).unwrap();
    for hidden in [
        "PRIVATE",
        "indicators",
        "context",
        "process",
        "invocationId",
        origin.branch.unwrap().as_str(),
    ] {
        assert!(!json.contains(hidden));
    }
    let after = view(65_000);
    assert_eq!((after.running, after.attention), (0, 44));
    assert_eq!(after.sessions.len(), 40);
}

#[test]
fn errors_can_be_investigated_in_completed_runs_and_do_not_make_clean_baselines() {
    let home = tempdir().unwrap();
    let path = home.path().join("fixture");
    fs::create_dir_all(&path).unwrap();
    let project = Project::open(home.path(), &path).unwrap();
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    let consent = store.set_activity_consent(true).unwrap();
    let one = run(&project, 1, 100, "error");
    let two = run(&project, 2, 200, "error");
    for run in [&one, &two] {
        store.append_events(consent, run, 300).unwrap();
    }
    let mut query = Selection {
        subject: one[0].session.id.clone(),
        baseline: None,
        focus: None,
    };
    let report = store.investigate(&query, 300).unwrap();
    assert_eq!(report.lead, Lead::Error);
    assert_eq!(report.subject.status, Status::Completed);
    assert!(report.summary.contains("Runtime errors 1"));
    query.baseline = Some(two[0].session.id.clone());
    assert!(matches!(
        store.investigate(&query, 300),
        Err(StoreError::Ineligible)
    ));
    let mut conflict = two[1].clone();
    conflict.kind = Kind::Gap;
    store.append_events(consent, &[conflict], 300).unwrap();
    let data = overview(home.path(), &project, 300).unwrap();
    let row = &data.sessions[0];
    assert!(row.state.conflict);
    assert!(row.action.is_none());
    assert_eq!(row.groups, [Group::Recent, Group::Attention]);
}
