#![cfg(unix)]
use agentbase_backend::{
    configuration::capture,
    history::{MAX_AGE_MS, Snapshot},
    inbox::{self, Change, Decision, Rule, State},
    inventory::scan,
    local::Project,
    registry::Runtime,
    storage::{Store, StoreError},
};
use serde_json::json;
use std::{fs, path::Path};
use tempfile::tempdir;

fn fixture(home: &Path) -> Project {
    let path = home.join("project");
    fs::create_dir_all(path.join(".claude")).unwrap();
    fs::create_dir_all(path.join(".codex")).unwrap();
    Project::open(home, &path).unwrap()
}
fn save(store: &mut Store, p: &Project, now: u64) -> Snapshot {
    let mut snapshot = capture(p, p.root.parent().unwrap(), &scan(p).unwrap()).unwrap();
    snapshot.observed_at = now;
    store.save(&snapshot).unwrap();
    snapshot
}

#[test]
fn adjacent_snapshots_record_redacted_changes_independently_of_collection() {
    let root = tempdir().unwrap();
    let home = root.path();
    let p = fixture(home);
    let claude = p.root.join(".claude/settings.json");
    let codex = p.root.join(".codex/config.toml");
    let script = p.root.join("PRIVATE_SCRIPT.sh");
    fs::write(
        &claude,
        r#"{"permissions":{"deny":["Bash(PRIVATE_RULE)"]}}"#,
    )
    .unwrap();
    fs::write(&codex, "sandbox_mode='read-only'").unwrap();
    let mut store = Store::open(home, &p.workspace).unwrap();
    assert!(!save(&mut store, &p, 100).incomplete());
    fs::write(&script, "PRIVATE_SCRIPT_CONTENT").unwrap();
    let data = json!({
        "permissions":{"allow":["Bash(PRIVATE_RULE)","Bash(PRIVATE_2)","Read(PRIVATE_3)","Edit(PRIVATE_4)"]},
        "hooks":{"PreToolUse":[{"hooks":[{"type":"command","command":"sh ./PRIVATE_SCRIPT.sh"}]}]}
    });
    fs::write(&claude, serde_json::to_vec(&data).unwrap()).unwrap();
    fs::write(&codex, "sandbox_mode='workspace-write'").unwrap();
    assert!(!save(&mut store, &p, 200).incomplete());
    save(&mut store, &p, 300);
    drop(store);
    let mut store = Store::open(home, &p.workspace).unwrap();
    let report = store.inbox(400, None).unwrap();
    assert!(!report.enabled);
    assert_eq!(report.history_coverage.compared, 2);
    assert_eq!(report.history_coverage.partial, 0);
    assert_eq!(report.summary.security, 3);
    assert_eq!(report.summary.notifications, 0);
    let summary = inbox::overview(home, &p, 401).unwrap();
    assert_eq!(summary.recent.len(), 3);
    for group in &report.groups {
        let change = group.history.as_ref().unwrap();
        assert_eq!((change.before, change.after), (1, 2));
        assert_eq!((change.before_at, change.after_at), (100, 200));
        assert_eq!(group.snapshot_id, Some(2));
        assert_eq!(group.runtime, Some(change.runtime));
        assert!(group.session.is_none() && group.examples.is_empty());
        assert!(!change.partial);
        assert_eq!(change.references.len(), change.count.min(3));
        match (change.runtime, group.rule) {
            (Runtime::ClaudeCode, Rule::HookChange) | (Runtime::Codex, Rule::AccessExpansion) => {
                assert_eq!(group.count, 1)
            }
            (Runtime::ClaudeCode, Rule::AccessExpansion) => assert_eq!(group.count, 4),
            _ => panic!("unexpected group"),
        }
    }
    let original = report
        .groups
        .iter()
        .find(|g| g.rule == Rule::HookChange)
        .unwrap();
    let update = || Change::Review {
        id: original.id.clone(),
        stamp: original.stamp.clone(),
        decision: Decision::Acknowledge {},
    };
    store.update_inbox(402, None, update()).unwrap();
    fs::write(&script, "OTHER_PRIVATE_VERSION").unwrap();
    save(&mut store, &p, 500);
    let additional = store.inbox(501, None).unwrap();
    assert_eq!(additional.groups.len(), 4);
    assert_eq!(additional.summary.open, 3);
    assert!(
        additional
            .groups
            .iter()
            .any(|g| g.id == original.id && g.review.state == State::Acknowledged)
    );
    let second = additional
        .groups
        .iter()
        .find(|g| g.rule == Rule::HookChange && g.id != original.id)
        .unwrap();
    assert_eq!(second.history.as_ref().unwrap().before, 3);
    assert_eq!(second.history.as_ref().unwrap().after, 4);
    assert!(
        !serde_json::to_string(&additional)
            .unwrap()
            .contains("PRIVATE")
    );
    let path = home
        .join(".skillhub/agentbase")
        .join(p.workspace.resource("storage/v1").as_str())
        .join("history.sqlite3");
    let count = |table: &str| {
        rusqlite::Connection::open(&path)
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get::<_, usize>(0)
            })
            .unwrap()
    };
    assert_eq!(count("inbox_reviews"), 1);
    assert_eq!(count("snapshot_changes"), 3);
    store.purge_history(1).unwrap();
    assert_eq!(count("inbox_reviews"), 0);
    assert_eq!(count("snapshot_changes"), 2);
    assert_eq!(store.inbox(505, None).unwrap().summary.total, 1);
    assert!(matches!(
        store.update_inbox(506, None, update()),
        Err(StoreError::Conflict)
    ));
    let late = store.inbox(301 + MAX_AGE_MS, None).unwrap();
    assert_eq!(late.summary.total, 0);
    assert_eq!(count("snapshot_changes"), 0);
    assert_eq!(store.list(301 + MAX_AGE_MS).unwrap().len(), 1);
    assert!(!fs::read(path).unwrap().windows(7).any(|w| w == b"PRIVATE"));
}

#[test]
fn invalid_overrides_clock_reversals_and_tighter_rules_do_not_invent_new_grants() {
    let root = tempdir().unwrap();
    let home = root.path();
    let p = fixture(home);
    let claude = p.root.join(".claude/settings.json");
    let codex = p.root.join(".codex/config.toml");
    let mut store = Store::open(home, &p.workspace).unwrap();
    fs::write(&claude, r#"{"permissions":{"ask":["Bash"]}}"#).unwrap();
    fs::write(&codex, "sandbox_mode='workspace-write'").unwrap();
    save(&mut store, &p, 1);
    fs::write(&claude, r#"{"permissions":{"deny":["Bash"]}}"#).unwrap();
    fs::write(&codex, "sandbox_mode='read-only'").unwrap();
    save(&mut store, &p, 2);
    fs::write(&claude, "{").unwrap();
    fs::write(&codex, "sandbox_mode =").unwrap();
    assert!(save(&mut store, &p, 3).incomplete());
    fs::write(&claude, r#"{"permissions":{"allow":["Bash"]}}"#).unwrap();
    fs::write(&codex, "sandbox_mode='workspace-write'").unwrap();
    save(&mut store, &p, 4);
    fs::write(&codex, "sandbox_mode='danger-full-access'").unwrap();
    save(&mut store, &p, 3);
    let report = store.inbox(5, None).unwrap();
    assert_eq!(report.summary.total, 0);
    assert!(report.incomplete);
    assert_eq!(report.history_coverage.compared, 3);
    assert_eq!(report.history_coverage.partial, 2);
    assert_eq!(report.history_coverage.unavailable, 1);
}
