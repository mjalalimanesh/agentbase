#![cfg(unix)]
use agentbase_backend::activity::{Adapter, observe_origin};
use agentbase_backend::local::Project;
use agentbase_backend::registry::Runtime;
use agentbase_backend::storage::{Store, StoreError};
use std::{fs, path::Path};
use tempfile::tempdir;

fn write(path: &Path, content: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn linked_worktree_needs_safe_bidirectional_paths_and_a_supported_head() {
    let temp = tempdir().unwrap();
    let parent = temp.path().join("trusted");
    let root = parent.join("feature");
    let git = root.join(".git");
    let data = parent.join("main/.git/worktrees/feature");
    write(&git, format!("gitdir: {}\n", data.display()));
    write(&data.join("HEAD"), "ref: refs/heads/PRIVATE-branch\n");
    let project = Project::open(&parent, &root).unwrap();
    assert!(project.workspace.worktree_id.is_none());
    let scan = || observe_origin(&project, None);
    assert!(scan().branch.is_none());
    write(&data.join("gitdir"), git.to_str().unwrap());
    let first = scan();
    assert!(first.worktree_id.is_some());
    assert!(first.branch.is_some());
    assert!(first.process.is_none());
    assert!(!serde_json::to_string(&first).unwrap().contains("PRIVATE"));
    write(&data.join("HEAD"), "ref: refs/heads/other\n");
    assert_ne!(first.branch, scan().branch);
    assert_eq!(first.worktree_id, scan().worktree_id);
    write(&data.join("HEAD"), "a".repeat(40));
    assert_eq!(first.worktree_id, scan().worktree_id);
    assert!(scan().branch.is_none());
    for invalid in [
        "ref: refs/heads/foo.lock",
        "ref: refs/heads/foo/../bar",
        "foo\nbar",
        "ref: refs/remotes/x",
    ] {
        write(&data.join("HEAD"), invalid);
        assert!(scan().worktree_id.is_none());
    }
    let outside = temp.path().join("outside/.git/worktrees/feature");
    write(&outside.join("HEAD"), "ref: refs/heads/x");
    write(&outside.join("gitdir"), git.to_str().unwrap());
    write(&git, format!("gitdir: {}", outside.display()));
    assert!(scan().worktree_id.is_none());
    let alias = parent.join("alias");
    std::os::unix::fs::symlink(temp.path().join("outside"), &alias).unwrap();
    write(
        &git,
        format!("gitdir: {}/.git/worktrees/feature", alias.display()),
    );
    assert!(scan().worktree_id.is_none());
    write(&git, format!("gitdir: {}", data.display()));
    write(&data.join("gitdir"), "elsewhere");
    write(&data.join("HEAD"), "ref: refs/heads/x");
    assert!(scan().worktree_id.is_none());
}

#[test]
fn origin_has_a_separate_grant_first_receipt_scope_and_retention() {
    let home = tempdir().unwrap();
    let root = home.path().join("demo");
    let head = root.join(".git/HEAD");
    write(&head, "ref: refs/heads/one");
    let project = Project::open(home.path(), &root).unwrap();
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    let mut reader = Adapter::new(Runtime::Codex, project.workspace.clone()).unwrap();
    let events = reader
        .ingest(br#"{"type":"thread.started","thread_id":"one"}"#, 100)
        .unwrap();
    let origin = observe_origin(&project, None);
    let grant = store.set_activity_consent(true).unwrap();
    assert!(!grant.connections);
    assert!(matches!(
        store.append_observation(grant, &events, 100, Some(&origin)),
        Err(StoreError::ConsentRequired)
    ));
    let extra = store.set_collection(true, true).unwrap();
    assert!(matches!(
        store.append_events(grant, &events, 100),
        Err(StoreError::ConsentRequired)
    ));
    store
        .append_observation(extra, &events, 100, Some(&origin))
        .unwrap();
    write(&head, "ref: refs/heads/two");
    assert_eq!(
        store
            .append_observation(extra, &events, 102, Some(&observe_origin(&project, None)))
            .unwrap(),
        0
    );
    let data = store.activity(103).unwrap();
    assert_eq!(data.sessions[0].origin.as_ref(), Some(&origin));
    assert_eq!(data.sessions[0].last_at, 100);
    store.set_collection(true, false).unwrap();
    assert!(store.activity(104).unwrap().sessions[0].disconnected);
    assert!(matches!(
        store.append_events(extra, &events, 200),
        Err(StoreError::ConsentRequired)
    ));
    store.purge_activity(data.entries[0].id).unwrap();
    let db = home
        .path()
        .join(".skillhub/agentbase")
        .join(project.workspace.resource("storage/v1").as_str())
        .join("history.sqlite3");
    let conn = rusqlite::Connection::open(db).unwrap();
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM stream_origins", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 0);
}

#[cfg(target_os = "linux")]
#[test]
fn selected_pid_needs_the_same_pipe_and_project_without_a_process_scan() {
    use agentbase_backend::local::now_ms;
    use std::io::{Write, pipe};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let home = tempdir().unwrap();
    let root = home.path().join("demo");
    write(&root.join(".git/HEAD"), "ref: refs/heads/first");
    let project = Project::open(home.path(), &root).unwrap();
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    store.set_collection(true, true).unwrap();
    use agentbase_backend::directories;
    let rev = directories::list(home.path()).unwrap().revision;
    let change = directories::Change::Replace {
        roots: vec![home.path().to_str().unwrap().to_owned()],
    };
    let preview = directories::preview(home.path(), &rev, &change).unwrap();
    directories::apply(home.path(), &rev, &change, &preview.review, true).unwrap();
    // A fixed byte forwarder stands in for an external CLI. No agent, Git or
    // shell is invoked. Keep the writing end open until the reader saves a row.
    for (index, cwd, matching_pipe) in [
        (1, root.as_path(), true),
        (2, home.path(), true),
        (3, root.as_path(), false),
    ] {
        let (read, writer) = pipe().unwrap();
        let mut producer = Command::new("/bin/cat")
            .env_clear()
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(writer)
            .spawn()
            .unwrap();
        let pid = if matching_pipe {
            producer.id()
        } else {
            std::process::id()
        };
        let mut observer = Command::new(env!("CARGO_BIN_EXE_agentbase-backend"))
            .env_clear()
            .env("HOME", home.path())
            .current_dir(&root)
            .args([
                "observe",
                "codex",
                "--metadata-only",
                "--source-pid",
                &pid.to_string(),
            ])
            .stdin(read)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = producer.stdin.take().unwrap();
        writeln!(
            input,
            r#"{{"type":"thread.started","thread_id":"sample-{index}"}}"#
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let session = loop {
            let data = store.activity(now_ms().unwrap()).unwrap();
            if let Some(session) = data.sessions.into_iter().find(|s| s.events == 1) {
                break session;
            }
            assert!(observer.try_wait().unwrap().is_none() && Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            session.origin.as_ref().unwrap().process.is_some(),
            index == 1
        );
        assert!(session.origin.as_ref().unwrap().branch.is_some());
        let json = serde_json::to_string(&session).unwrap();
        assert!(!json.contains("sample-") && !json.contains("first") && !json.contains("/tmp/"));
        writeln!(input, r#"{{"type":"turn.completed"}}"#).unwrap();
        drop(input);
        assert!(producer.wait().unwrap().success());
        let result = observer.wait_with_output().unwrap();
        assert!(result.status.success() && result.stdout.is_empty() && result.stderr.is_empty());
    }
}

#[test]
fn idle_and_waiting_require_explicit_current_hook_evidence() {
    use agentbase_backend::activity::{Status, project_hook};
    let home = tempdir().unwrap();
    let root = home.path().join("fixture");
    fs::create_dir(&root).unwrap();
    let project = Project::open(home.path(), &root).unwrap();
    let mut store = Store::open(home.path(), &project.workspace).unwrap();
    let grant = store.set_collection(true, true).unwrap();
    let delivery =
        |name, kind| {
            project_hook(&project, &serde_json::to_vec(&serde_json::json!({
        "cwd":root,"session_id":"PRIVATE", "hook_event_name":name, "notification_type":kind,
        "message":"PRIVATE-TEXT", "last_assistant_message":"PRIVATE-RESULT",
    })).unwrap()).unwrap().unwrap()
        };
    let events = [
        ("SessionStart", "", 100, Status::Running),
        ("Notification", "idle_prompt", 200, Status::Idle),
        ("Notification", "permission_prompt", 300, Status::Waiting),
        ("UserPromptSubmit", "", 400, Status::Running),
        ("Notification", "elicitation_dialog", 500, Status::Waiting),
        ("SessionEnd", "", 600, Status::Unknown),
    ];
    for (name, kind, at, expected) in events {
        store
            .record_hook(grant, delivery(name, kind), at, None)
            .unwrap();
        let current = store.activity(at + 59999).unwrap();
        let session = &current.sessions[0];
        assert_eq!(session.status, expected);
        assert_eq!(session.last_at, at);
        assert!(!session.stale);
        let later = store.activity(at + 60000).unwrap();
        assert_eq!(later.sessions[0].status, Status::Unknown);
        assert_eq!(later.sessions[0].stale, name != "SessionEnd");
    }
    let mut reader = Adapter::new(Runtime::ClaudeCode, project.workspace.clone()).unwrap();
    let rows = reader
        .ingest(
            br#"{"type":"system","subtype":"init","session_id":"PRIVATE"}"#,
            650,
        )
        .unwrap();
    store.append_events(grant, &rows, 650).unwrap();
    let current = store.activity(651).unwrap();
    assert_eq!(current.sessions.len(), 2);
    assert!(!serde_json::to_string(&current).unwrap().contains("PRIVATE"));
    let pending = delivery("UserPromptSubmit", "");
    store.set_collection(true, false).unwrap();
    store.set_collection(true, true).unwrap();
    assert!(matches!(
        store.record_hook(grant, pending, 700, None),
        Err(StoreError::ConsentRequired)
    ));
}
