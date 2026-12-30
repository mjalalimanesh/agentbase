#![cfg(target_os = "linux")]

use agentbase_backend::{
    activity::{Adapter, observe_origin},
    comparison::{ChangeKind, compare},
    configuration::{Detail, capture},
    inventory::scan,
    investigation::{Lead, Match, Selection},
    local::{Project, now_ms},
    model::SessionId,
    registry::Runtime,
    storage::{Store, StoreError},
};
use serde_json::json;
use std::{fs, path::Path};
use tempfile::TempDir;

fn write(path: &Path, value: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, value).unwrap();
}

struct Fixture {
    home: TempDir,
    main: Project,
    feature: Project,
    a: Store,
    b: Store,
}

fn linked(parent: &Path, main: &str, name: &str) -> Project {
    let dot = parent.join(name).join(".git");
    let private = parent.join(main).join(".git/worktrees").join(name);
    write(&dot, format!("gitdir: {}\n", private.display()));
    write(&private.join("HEAD"), format!("ref: refs/heads/{name}\n"));
    write(&private.join("gitdir"), format!("{}\n", dot.display()));
    write(&private.join("commondir"), "../..\n");
    Project::open(parent, &parent.join(name)).unwrap()
}

impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let parent = home.path().join("PRIVATE-projects");
        let root = parent.join("PRIVATE-main");
        write(&root.join(".git/HEAD"), "ref: refs/heads/PRIVATE-main\n");
        fs::create_dir(root.join(".git/objects")).unwrap();
        let main = Project::open(&parent, &root).unwrap();
        let feature = linked(&parent, "PRIVATE-main", "PRIVATE-feature");
        let mut a = Store::open(home.path(), &main.workspace).unwrap();
        let mut b = Store::open(home.path(), &feature.workspace).unwrap();
        a.set_collection(true, true).unwrap();
        b.set_collection(true, true).unwrap();
        Self {
            home,
            main,
            feature,
            a,
            b,
        }
    }
    fn save(&mut self) {
        let home = self.home.path();
        for (p, store) in [(&self.main, &mut self.a), (&self.feature, &mut self.b)] {
            let (saved, scan) = store.save_worktree(p, home).unwrap();
            assert!(saved.comparable);
            assert_eq!(scan.workspace, p.workspace);
            assert!(store.list(saved.observed_at).unwrap()[0].comparable);
        }
    }
    fn seed(&mut self, at: u64) -> Selection {
        let baseline = record(&self.main, &mut self.a, at, "ok", true, true);
        let subject = record(&self.feature, &mut self.b, at + 20, "fail", false, true);
        Selection {
            subject,
            baseline: Some(baseline),
            focus: None,
        }
    }
}

fn record(
    project: &Project,
    store: &mut Store,
    at: u64,
    id: &str,
    success: bool,
    context: bool,
) -> SessionId {
    let mut input = Adapter::new(Runtime::Codex, project.workspace.clone()).unwrap();
    let events=[
        json!({"type":"thread.started","thread_id":id}),
        json!({"type":"item.started","item":{"type":"command_execution","id":"call","command":"npm test PRIVATE_TARGET"}}),
        json!({"type":"item.completed","item":{"type":"command_execution","id":"call","status":if success {"completed"}else{"denied"},"exit_code":if success {0}else{1}}}),
        json!({"type":if success {"turn.completed"}else{"turn.failed"}})
    ].iter().enumerate().flat_map(|(i,e)|input.ingest(&serde_json::to_vec(e).unwrap(),at+i as u64).unwrap()).collect::<Vec<_>>();
    let origin = context.then(|| observe_origin(project, None));
    if let Some(value) = &origin {
        assert!(value.checkout_id.is_some());
    }
    store
        .append_observation(
            store.activity_permission().unwrap(),
            &events,
            at + 5,
            origin.as_ref(),
        )
        .unwrap();
    events[0].session.id.clone()
}

#[test]
fn aligned_observations_preserve_local_ids_and_compare_only_declared_differences() {
    let mut f = Fixture::new();
    for (project, policy, instructions) in [(&f.main, "ask", "old"), (&f.feature, "deny", "new")] {
        write(
            &project.root.join(".claude/settings.json"),
            format!(
                r#"{{"permissions":{{"{policy}":["Bash(PRIVATE)"],"allow":["Read(PRIVATE)"]}}}}"#
            ),
        );
        write(
            &project.root.join(".codex/config.toml"),
            "sandbox_mode = 'workspace-write'\n",
        );
        write(
            &project.root.join("AGENTS.md"),
            format!("PRIVATE {instructions}"),
        );
        write(
            &project.root.join(".agents/skills/PRIVATE-one/SKILL.md"),
            "---\nname: one\ndescription: demo\n---\nPRIVATE unchanged",
        );
        write(
            &project.root.join(".agents/skills/PRIVATE-two/SKILL.md"),
            format!("---\nname: two\ndescription: demo\n---\n{instructions}"),
        );
    }
    f.save();
    let at = now_ms().unwrap();
    let selection = f.seed(at);
    let now = at + 30;
    let home = f.home.path();
    let candidates =
        f.b.worktree_baselines(home, &f.feature, &f.main.root, &selection.subject, now)
            .unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(Some(&candidates[0].id), selection.baseline.as_ref());
    let report =
        f.b.investigate_worktree(home, &f.feature, &f.main.root, &selection, now)
            .unwrap();
    assert_eq!(report.lead, Lead::Denied);
    assert_eq!(report.alignment, Some(Match::SameCategory));
    assert_eq!(
        report.baseline.as_ref().unwrap().focus().snapshot_id,
        Some(1)
    );
    assert_eq!(report.subject.focus().snapshot_id, Some(1));
    assert!(report.summary.contains("Linked Git checkouts"));
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    let diff = report.comparison.unwrap();
    assert_eq!(diff.changes.len(), 1);
    assert_eq!(diff.changes[0].kind, ChangeKind::ContentChanged);
    let rules = diff.permission_changes.unwrap();
    assert_eq!(rules.len(), 2);
    assert!(rules.iter().all(|r| !r.review_expansion));
    let facts = diff.configuration_changes.unwrap();
    assert_eq!(facts.len(), 2);
    assert!(
        facts
            .iter()
            .any(|c| matches!(c.before.as_ref().unwrap().detail, Detail::Instruction))
    );
    let a = f.a.load(1, now).unwrap();
    let b = f.b.load(1, now).unwrap();
    assert_ne!(a.resources[0].id, b.resources[0].id);
    assert!(matches!(compare(&a, &b), Err(StoreError::WrongWorkspace)));
    assert!(matches!(
        f.b.investigate(&selection, now),
        Err(StoreError::Missing)
    ));
}

#[test]
fn same_parent_is_insufficient_and_replaced_directories_break_the_association() {
    let mut f = Fixture::new();
    f.save();
    let at = now_ms().unwrap();
    let selection = f.seed(at);
    let now = at + 30;
    let home = f.home.path();
    let parent = f.main.root.parent().unwrap();
    let same = parent.join("unrelated");
    write(&same.join(".git/HEAD"), "ref: refs/heads/PRIVATE-main\n");
    fs::create_dir(same.join(".git/objects")).unwrap();
    let alias = parent.join("alias");
    std::os::unix::fs::symlink(&f.main.root, &alias).unwrap();
    let mut reject = |peer: &Path| {
        assert!(matches!(
            f.b.worktree_baselines(home, &f.feature, peer, &selection.subject, now),
            Err(StoreError::WorktreeRequired)
        ));
        assert!(matches!(
            f.b.investigate_worktree(home, &f.feature, peer, &selection, now),
            Err(StoreError::WorktreeRequired)
        ));
    };
    for wrong in [&same, &f.feature.root, &alias, &home.join("outside")] {
        reject(wrong);
    }
    let file = f.main.root.join(".git/worktrees/PRIVATE-feature/commondir");
    write(&file, "../../../unrelated/.git");
    reject(&f.main.root);
    write(&file, "../..\n");
    let reverse = file.with_file_name("gitdir");
    write(&reverse, format!("{}\n", same.join(".git").display()));
    reject(&f.main.root);
    write(&reverse, f.feature.root.join(".git").to_str().unwrap());
    // Same pathname and identical Git pointers, different checkout directory.
    let pointer = fs::read(f.feature.root.join(".git")).unwrap();
    fs::rename(&f.feature.root, parent.join("moved")).unwrap();
    write(&f.feature.root.join(".git"), pointer);
    reject(&f.main.root);
}

#[test]
fn projection_requires_an_explicit_capture_and_does_not_survive_purge_or_revocation() {
    let mut f = Fixture::new();
    let home = f.home.path();
    f.a.set_collection(true, false).unwrap();
    assert!(matches!(
        f.a.save_worktree(&f.main, home),
        Err(StoreError::WorktreeRequired)
    ));
    f.a.set_collection(true, true).unwrap();
    let capture_one = |p: &Project, s: &mut Store| {
        s.save(&capture(p, home, &scan(p).unwrap()).unwrap())
            .unwrap()
    };
    let ordinary = capture_one(&f.main, &mut f.a);
    assert!(!ordinary.comparable);
    let ordinary_at = ordinary.observed_at;
    let older = record(&f.main, &mut f.a, ordinary_at, "before", true, true);
    f.save();
    let at = now_ms().unwrap() + 30;
    let selection = f.seed(at);
    let home = f.home.path();
    let now = at + 60;
    let report = |s: &mut Store, baseline: SessionId| {
        s.investigate_worktree(
            home,
            &f.feature,
            &f.main.root,
            &Selection {
                subject: selection.subject.clone(),
                baseline: Some(baseline),
                focus: None,
            },
            now,
        )
    };
    let result = report(&mut f.b, older).unwrap();
    assert!(result.comparison.is_none());
    assert!(
        result
            .summary
            .contains("Both events need retained worktree snapshots")
    );
    let baseline = selection.baseline.unwrap();
    let success = report(&mut f.b, baseline.clone()).unwrap();
    assert!(success.comparison.unwrap().changes.is_empty());
    f.b.purge_history(1).unwrap();
    assert!(
        report(&mut f.b, baseline.clone())
            .unwrap()
            .comparison
            .is_none()
    );
    assert!(f.a.list(now).unwrap().iter().any(|s| s.comparable));
    f.a.set_collection(true, false).unwrap();
    assert!(matches!(
        report(&mut f.b, baseline.clone()),
        Err(StoreError::WorktreeRequired)
    ));
    let snapshots = f.a.list(now).unwrap();
    assert_eq!(snapshots.len(), 2);
    assert!(snapshots.iter().all(|s| !s.comparable));
    // A fresh grant cannot re-authorize a previous session or projection.
    f.a.set_collection(true, true).unwrap();
    assert!(matches!(
        report(&mut f.b, baseline),
        Err(StoreError::WorktreeRequired)
    ));
    let fresh = record(&f.main, &mut f.a, now, "after", true, true);
    assert!(report(&mut f.b, fresh).unwrap().comparison.is_none());
}

#[test]
fn candidates_need_a_current_start_and_only_the_selected_completed_run_is_returned() {
    let mut f = Fixture::new();
    let parent = f.main.root.parent().unwrap();
    let other = linked(parent, "PRIVATE-main", "PRIVATE-other");
    let home = f.home.path();
    let mut store = Store::open(home, &other.workspace).unwrap();
    store.set_collection(true, true).unwrap();
    let at = now_ms().unwrap();
    let ok = record(&other, &mut store, at, "ok", true, true);
    let bad = record(&other, &mut store, at, "fail", false, true);
    let plain = record(&other, &mut store, at, "plain", true, false);
    let subject = record(&f.feature, &mut f.b, at, "failed", false, true);
    let now = at + 20;
    let list =
        f.b.worktree_baselines(home, &f.feature, &other.root, &subject, now)
            .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, ok);
    for id in [bad, plain] {
        assert!(
            f.b.investigate_worktree(
                home,
                &f.feature,
                &other.root,
                &Selection {
                    subject: subject.clone(),
                    baseline: Some(id),
                    focus: None
                },
                now
            )
            .is_err()
        );
    }
    store.purge_activity(1).unwrap();
    assert!(
        f.b.worktree_baselines(home, &f.feature, &other.root, &subject, now)
            .unwrap()
            .is_empty()
    );
    f.b.set_collection(false, false).unwrap();
    assert!(matches!(
        f.b.worktree_baselines(home, &f.feature, &other.root, &subject, now),
        Err(StoreError::WorktreeRequired)
    ));
}
