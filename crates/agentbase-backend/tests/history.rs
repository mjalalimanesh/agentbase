#![cfg(unix)]
use agentbase_backend::{
    history::{MAX_AGE_MS, MAX_SNAPSHOTS, Snapshot},
    inventory::scan,
    local::Project,
    model::Workspace,
    storage::{Store, StoreError},
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};
use tempfile::tempdir;

fn database(home: &Path, workspace: &Workspace) -> PathBuf {
    home.join(".skillhub/agentbase")
        .join(workspace.resource("storage/v1").as_str())
        .join("history.sqlite3")
}

fn fixture(dir: &Path) -> Snapshot {
    let project = dir.join("sensitive-project-name");
    let path = project.join(".agents/skills/sensitive-skill-name");
    fs::create_dir_all(&path).unwrap();
    fs::write(
        path.join("SKILL.md"),
        "---\ndescription: PRIVATE_SAMPLE\n---\nsecret fixture body",
    )
    .unwrap();
    fs::create_dir(project.join(".agents/skills/bad-name")).unwrap();
    fs::write(
        project.join(".agents/skills/bad-name/SKILL.md"),
        "---\n[bad\n---",
    )
    .unwrap();
    Snapshot::from(&scan(&Project::open(dir, &project).unwrap()).unwrap())
}

#[test]
fn projection_omits_private_values_before_storage_and_survives_restart() {
    let home = tempdir().unwrap();
    let snapshot = fixture(home.path());
    let path = database(home.path(), &snapshot.workspace);
    let mut store = Store::open(home.path(), &snapshot.workspace).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    let saved = store.save(&snapshot).unwrap();
    assert!(saved.incomplete);
    drop(store);
    let file = fs::read(&path).unwrap();
    let projection = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(projection["origin"], "localFilesystem");
    assert_eq!(projection["scope"], "project");
    assert_eq!(projection["sensitivity"], "privateMetadata");
    let serialized = serde_json::to_string(&snapshot).unwrap();
    for value in [
        "sensitive-project-name",
        "sensitive-skill-name",
        "bad-name",
        "PRIVATE_SAMPLE",
        "secret fixture body",
    ] {
        assert!(!serialized.contains(value));
        assert!(!file.windows(value.len()).any(|p| p == value.as_bytes()));
    }
    let mut reopened = Store::open(home.path(), &snapshot.workspace).unwrap();
    assert_eq!(
        reopened.load(saved.id, snapshot.observed_at).unwrap(),
        snapshot
    );
    let other = Workspace::new(&home.path().join("other"), None);
    let mut separate = Store::open(home.path(), &other).unwrap();
    assert!(matches!(
        separate.save(&snapshot),
        Err(StoreError::WrongWorkspace)
    ));
    assert!(separate.list(snapshot.observed_at).unwrap().is_empty());
    assert_eq!(reopened.purge_history(saved.id).unwrap(), 1);
    drop(reopened);
    let mut reopened = Store::open(home.path(), &snapshot.workspace).unwrap();
    assert!(matches!(
        reopened.load(saved.id, snapshot.observed_at),
        Err(StoreError::Missing)
    ));
    assert!(reopened.list(snapshot.observed_at).unwrap().is_empty());
    assert!(reopened.save(&snapshot).unwrap().id > saved.id);
}

#[test]
fn retention_applies_to_load_and_list_across_restarts() {
    let home = tempdir().unwrap();
    let mut snapshot = fixture(home.path());
    let mut store = Store::open(home.path(), &snapshot.workspace).unwrap();
    for i in 1..=MAX_SNAPSHOTS + 2 {
        snapshot.observed_at = i as u64;
        store.save(&snapshot).unwrap();
    }
    drop(store);
    let mut store = Store::open(home.path(), &snapshot.workspace).unwrap();
    let list = store.list(snapshot.observed_at).unwrap();
    assert_eq!(list.len(), MAX_SNAPSHOTS);
    assert_eq!(list.last().unwrap().id, 3);
    assert_eq!(list[0].observed_at, snapshot.observed_at);
    assert!(matches!(
        store.load(list[0].id, snapshot.observed_at + MAX_AGE_MS + 1),
        Err(StoreError::Missing)
    ));
    assert!(store.list(0).unwrap().is_empty());
}

#[test]
fn refuse_unsafe_state_files_newer_schemas_and_aliased_directories() {
    let home = tempdir().unwrap();
    let snapshot = fixture(home.path());
    let open = || Store::open(home.path(), &snapshot.workspace);
    let path = database(home.path(), &snapshot.workspace);
    drop(open().unwrap());
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version=999;").unwrap();
    drop(conn);
    assert!(matches!(open(), Err(StoreError::Schema)));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(open(), Err(StoreError::UnsafePath)));
    fs::remove_file(&path).unwrap();
    let target = home.path().join("untouched");
    fs::write(&target, "keep").unwrap();
    symlink(&target, &path).unwrap();
    assert!(matches!(open(), Err(StoreError::UnsafePath)));
    assert_eq!(fs::read_to_string(target).unwrap(), "keep");
    let other = tempdir().unwrap();
    symlink(
        home.path().join(".skillhub"),
        other.path().join(".skillhub"),
    )
    .unwrap();
    assert!(matches!(
        Store::open(other.path(), &snapshot.workspace),
        Err(StoreError::UnsafePath)
    ));
}

#[test]
fn restarting_after_an_uncommitted_change_keeps_the_last_snapshot() {
    let home = tempdir().unwrap();
    let snapshot = fixture(home.path());
    let mut store = Store::open(home.path(), &snapshot.workspace).unwrap();
    let saved = store.save(&snapshot).unwrap();
    drop(store);
    let conn = rusqlite::Connection::open(database(home.path(), &snapshot.workspace)).unwrap();
    conn.execute_batch("BEGIN IMMEDIATE; DELETE FROM snapshots;")
        .unwrap();
    drop(conn);
    let mut store = Store::open(home.path(), &snapshot.workspace).unwrap();
    assert_eq!(store.list(snapshot.observed_at).unwrap(), [saved]);
}

#[test]
fn compare_external_changes_moves_and_ambiguous_duplicates() {
    use agentbase_backend::comparison::{ChangeKind::*, compare};
    let parent = tempdir().unwrap();
    let dir = parent.path().join("project");
    let skills = dir.join(".pi/skills");
    fs::create_dir_all(skills.join("first")).unwrap();
    let project = Project::open(parent.path(), &dir).unwrap();
    let capture = || Snapshot::from(&scan(&project).unwrap());
    fs::write(skills.join("first/SKILL.md"), "initial").unwrap();
    let first = capture();
    assert!(compare(&first, &capture()).unwrap().changes.is_empty());
    fs::write(skills.join("first/SKILL.md"), "second").unwrap();
    assert_eq!(
        compare(&first, &capture()).unwrap().changes[0].kind,
        ContentChanged
    );
    let second = capture();
    let shared = dir.join(".agents/skills");
    fs::create_dir_all(&shared).unwrap();
    fs::rename(skills.join("first"), shared.join("other")).unwrap();
    let moved = capture();
    let result = compare(&second, &moved).unwrap();
    assert_eq!(result.changes.len(), 1);
    assert_eq!(result.changes[0].kind, PossibleMove);
    assert_eq!(result.changes[0].new_consumers.len(), 11);
    assert_eq!(result.changes[0].affected.len(), 12);
    fs::create_dir(shared.join("duplicate")).unwrap();
    fs::write(shared.join("duplicate/SKILL.md"), "second").unwrap();
    let ambiguous = compare(&second, &capture()).unwrap();
    assert_eq!(ambiguous.changes.len(), 3);
    assert!(ambiguous.changes.iter().all(|c| c.kind != PossibleMove));
    fs::create_dir(shared.join("other/scripts")).unwrap();
    assert!(
        compare(&moved, &capture())
            .unwrap()
            .changes
            .iter()
            .any(|c| c.scripts_added)
    );
}

#[test]
fn purging_a_reviewed_list_preserves_concurrent_captures() {
    let home = tempdir().unwrap();
    let snapshot = fixture(home.path());
    let mut store = Store::open(home.path(), &snapshot.workspace).unwrap();
    let reviewed = store.save(&snapshot).unwrap();
    let mut other = Store::open(home.path(), &snapshot.workspace).unwrap();
    let later = other.save(&snapshot).unwrap();
    assert_eq!(store.purge_history(reviewed.id).unwrap(), 1);
    assert_eq!(store.list(snapshot.observed_at).unwrap(), [later]);
}

#[test]
fn review_new_allow_and_removed_denial_without_exposing_rule_text() {
    use agentbase_backend::{
        comparison::compare,
        settings::{Policy, inspect},
    };
    let home = tempdir().unwrap();
    let snapshot = fixture(home.path());
    let project = Project::open(home.path(), &home.path().join("sensitive-project-name")).unwrap();
    let file = project.root.join(".claude/settings.local.json");
    fs::create_dir(file.parent().unwrap()).unwrap();
    let observe = || {
        snapshot
            .clone()
            .with_permissions(&inspect(&project, home.path()).unwrap())
    };
    fs::write(
        &file,
        r#"{"permissions":{"deny":["Read(private-canary)"]}}"#,
    )
    .unwrap();
    let before = observe();
    fs::write(
        &file,
        r#"{"permissions":{"allow":["Bash(private-canary)"],"ask":["Edit"]}}"#,
    )
    .unwrap();
    let after = observe();
    let diff = compare(&before, &after).unwrap();
    assert!(
        !serde_json::to_string(&diff)
            .unwrap()
            .contains("private-canary")
    );
    let changes = diff.permission_changes.unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(changes.iter().filter(|c| c.review_expansion).count(), 2);
    assert!(
        changes
            .iter()
            .any(|c| !c.added && c.rule.policy == Policy::Deny && c.review_expansion)
    );
    assert!(
        compare(&snapshot, &before)
            .unwrap()
            .permission_changes
            .is_none()
    );
    fs::write(&file, "{").unwrap();
    assert!(compare(&after, &observe()).unwrap().incomplete);
}

#[test]
fn identical_rules_flag_one_expansion_only_when_the_strongest_policy_weakens() {
    use agentbase_backend::{comparison::compare, settings::inspect};
    let home = tempdir().unwrap();
    let snapshot = fixture(home.path());
    let project = Project::open(home.path(), &home.path().join("sensitive-project-name")).unwrap();
    let dir = project.root.join(".claude");
    fs::create_dir(&dir).unwrap();
    let observe = |project_policy: &str, local_policy: &str| {
        for (file, policy) in [
            ("settings.json", project_policy),
            ("settings.local.json", local_policy),
        ] {
            let body = if policy.is_empty() {
                "{}".to_owned()
            } else {
                format!(r#"{{"permissions":{{"{policy}":["Bash(PRIVATE)"]}}}}"#)
            };
            fs::write(dir.join(file), body).unwrap();
        }
        snapshot
            .clone()
            .with_permissions(&inspect(&project, home.path()).unwrap())
    };
    for (old, new, expected) in [
        (("ask", ""), ("deny", ""), 0),
        (("allow", ""), ("ask", ""), 0),
        (("allow", "deny"), ("allow", ""), 1),
        (("allow", "deny"), ("ask", "deny"), 0),
        (("deny", ""), ("", "deny"), 0),
        (("ask", "ask"), ("", "ask"), 0),
        (("ask", ""), ("allow", ""), 1),
        (("deny", ""), ("allow", ""), 1),
        (("deny", ""), ("ask", ""), 1),
        (("deny", "ask"), ("", ""), 1),
        (("", ""), ("allow", "deny"), 0),
        (("", ""), ("allow", "allow"), 1),
        (("allow", ""), ("", ""), 0),
    ] {
        let before = observe(old.0, old.1);
        let after = observe(new.0, new.1);
        let changes = compare(&before, &after)
            .unwrap()
            .permission_changes
            .unwrap();
        assert_eq!(
            changes.iter().filter(|r| r.review_expansion).count(),
            expected,
            "{old:?} to {new:?}"
        );
    }
}
