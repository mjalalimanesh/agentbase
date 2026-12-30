use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
};

const SHARED: &str =
    "{\r\n // retain\r\n \"spinnerTipsEnabled\":true,\r\n \"other\":\"PRIVATE\"\r\n}\r\n";
const LOCAL: &str = "{\"showTurnDuration\":false, \"other\":5}";
const CODEX: &str = "web_search='live'\n[features]\nhooks=false # retain\n";

fn setup(home: &Path) -> (Project, [PathBuf; 3], Request) {
    let root = home.join("test");
    for folder in [".claude", ".codex"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let paths =
        [Destination::Shared, Destination::Local, Destination::Codex].map(|d| root.join(d.path()));
    for (file, text) in paths.iter().zip([SHARED, LOCAL, CODEX]) {
        fs::write(file, text).unwrap();
    }
    let changes = vec![
        Change::Set {
            layer: Layer::Project,
            key: Key::DisableAllHooks,
            value: true,
        },
        Change::Unset {
            layer: Layer::Project,
            key: Key::SpinnerTipsEnabled,
        },
        Change::Set {
            layer: Layer::Local,
            key: Key::ShowTurnDuration,
            value: true,
        },
        Change::Codex {
            key: codex::Field::Search,
            value: codex::Value::Cached,
        },
        Change::Codex {
            key: codex::Field::Hooks,
            value: codex::Value::Enabled,
        },
    ];
    (
        Project::open(home, &root).unwrap(),
        paths,
        Request::Update { changes },
    )
}

fn contents(paths: &[PathBuf; 3]) -> [String; 3] {
    std::array::from_fn(|i| fs::read_to_string(&paths[i]).unwrap())
}

fn run(home: &Path, project: &Project, request: &Request) -> Report {
    let preview = preview(home, project, request).unwrap();
    apply(home, project, request, &preview.token).unwrap()
}

#[test]
fn replace_three_files_once_and_undo_without_exposing_backups() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, paths, request) = setup(home);
    let plan = preview(home, &project, &request).unwrap();
    assert_eq!(plan.files.len(), 3);
    assert_eq!(plan.files[0].changes.len(), 2);
    assert_eq!(contents(&paths), [SHARED, LOCAL, CODEX]);
    assert!(list(home, &project).unwrap().records.is_empty());
    assert!(!home.join(".skillhub").exists());
    let applied = apply(home, &project, &request, &plan.token).unwrap();
    assert_eq!(applied.outcome, Outcome::Applied);
    assert!(
        applied
            .files
            .iter()
            .all(|f| f.current == Current::Applied && f.progress == Progress::Installed)
    );
    let history = list(home, &project).unwrap();
    assert_eq!(history.records.len(), 1);
    assert!(
        !serde_json::to_string(&(plan, history))
            .unwrap()
            .contains("PRIVATE")
    );
    let written = contents(&paths);
    assert!(written[0].contains("PRIVATE") && !written[0].contains("spinnerTipsEnabled"));
    assert!(written[1].contains("true"));
    assert!(written[2].contains("hooks=true # retain"));
    let next = preview(home, &project, &request).unwrap();
    assert!(next.files.is_empty());
    assert_eq!(next.skipped.len(), 3);
    assert!(matches!(
        apply(home, &project, &request, &next.token),
        Err(EditError::NoChange)
    ));
    let record = journal::directory(home, &project, false)
        .unwrap()
        .unwrap()
        .join(format!("{}.json", applied.id));
    assert_eq!(
        fs::metadata(&record).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let undo = run(
        home,
        &project,
        &Request::Restore {
            id: applied.id.clone(),
        },
    );
    assert_eq!(undo.reverts.as_ref(), Some(&applied.id));
    assert_eq!(contents(&paths), [SHARED, LOCAL, CODEX]);
    run(home, &project, &Request::Restore { id: undo.id });
    assert_eq!(contents(&paths), written);
    assert!(delete(home, &project, "../invalid").is_err());
    delete(home, &project, &applied.id).unwrap();
    assert!(!record.exists());
    assert_eq!(list(home, &project).unwrap().records.len(), 2);
}

#[test]
fn every_injected_failure_rolls_back_only_installed_files() {
    for stop in 0..3 {
        let root = tempfile::tempdir().unwrap();
        let home = root.path();
        let (project, paths, request) = setup(home);
        let token = preview(home, &project, &request).unwrap().token;
        let report = execute(home, &project, &request, &token, None, |step, index| {
            if step == Step::AfterWrite && index == stop {
                return Err(EditError::Io);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(report.outcome, Outcome::RolledBack);
        assert_eq!(contents(&paths), [SHARED, LOCAL, CODEX]);
        for (i, f) in report.files.iter().enumerate() {
            assert_eq!(
                f.progress,
                if i <= stop {
                    Progress::Restored
                } else {
                    Progress::Untouched
                }
            );
            assert_eq!(f.current, Current::Prior);
        }
        assert!(
            preview(home, &project, &Request::Restore { id: report.id })
                .unwrap()
                .files
                .is_empty()
        );
    }
}

#[test]
fn recover_after_each_interrupted_exchange_from_durable_evidence() {
    for stop in 0..3 {
        let root = tempfile::tempdir().unwrap();
        let home = root.path();
        let (project, paths, request) = setup(home);
        let token = preview(home, &project, &request).unwrap().token;
        // Unwind before the post-exchange journal write. No cleanup path runs.
        let stopped = catch_unwind(AssertUnwindSafe(|| {
            execute(home, &project, &request, &token, None, |step, index| {
                assert!(
                    step != Step::AfterWrite || index != stop,
                    "simulated interruption"
                );
                Ok(())
            })
        }));
        assert!(stopped.is_err());
        let reopened = Project::open(home, &project.root).unwrap();
        let record = list(home, &reopened).unwrap().records.pop().unwrap();
        assert_eq!(record.outcome, Outcome::Unfinished);
        assert_eq!(record.files[stop].progress, Progress::Installing);
        for (index, file) in record.files.iter().enumerate() {
            assert_eq!(
                file.current,
                if index <= stop {
                    Current::Applied
                } else {
                    Current::Prior
                }
            );
        }
        let restore = Request::Restore { id: record.id };
        let plan = preview(home, &reopened, &restore).unwrap();
        assert_eq!(plan.files.len(), stop + 1);
        assert_eq!(plan.skipped.len(), 2 - stop);
        run(home, &reopened, &restore);
        assert_eq!(contents(&paths), [SHARED, LOCAL, CODEX]);
    }
}

#[test]
fn competing_writer_during_rollback_is_preserved_and_reported() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, paths, request) = setup(home);
    let plan = preview(home, &project, &request).unwrap();
    let report = execute(
        home,
        &project,
        &request,
        &plan.token,
        None,
        |step, index| {
            if step == Step::BeforeWrite && index == 2 {
                return Err(EditError::Io);
            }
            if step == Step::BeforeRollback && index == 0 {
                fs::write(&paths[0], "{\"outside\":true}")?;
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(report.outcome, Outcome::Attention);
    assert_eq!(report.files[0].current, Current::Changed);
    assert_eq!(report.files[1].progress, Progress::Restored);
    assert_eq!(report.files[2].progress, Progress::Untouched);
    assert_eq!(contents(&paths), ["{\"outside\":true}", LOCAL, CODEX]);
    let restore = preview(home, &project, &Request::Restore { id: report.id }).unwrap();
    assert!(restore.files.is_empty());
    assert_eq!(restore.skipped[0].reason, Reason::Diverged);
}

#[test]
fn selective_recovery_skips_same_field_conflicts_and_rechecks_preview() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, paths, request) = setup(home);
    let record = run(home, &project, &request);
    let written = contents(&paths);
    fs::write(&paths[0], written[0].replace("PRIVATE", "DIFFERENT")).unwrap();
    fs::write(&paths[1], "{\"showTurnDuration\":false,\"manual\":true}").unwrap();
    fs::write(&paths[2], written[2].replace("retain", "outside")).unwrap();
    let restore = Request::Restore { id: record.id };
    let plan = preview(home, &project, &restore).unwrap();
    assert_eq!(plan.files.len(), 2);
    assert!(plan.files.iter().all(|f| f.selective));
    assert_eq!(plan.skipped[0].reason, Reason::Diverged);
    fs::write(&paths[2], written[2].replace("retain", "again")).unwrap();
    assert!(matches!(
        apply(home, &project, &restore, &plan.token),
        Err(EditError::Conflict)
    ));
    run(home, &project, &restore);
    let current = contents(&paths);
    assert!(
        current[0].contains("DIFFERENT")
            && current[0].contains("spinnerTipsEnabled")
            && !current[0].contains("disableAllHooks")
    );
    assert!(current[1].contains("manual"));
    assert_eq!(current[2], CODEX.replace("retain", "again"));
}

#[test]
fn refuse_untrusted_targets_and_stale_or_malformed_input() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, paths, request) = setup(home);
    let plan = preview(home, &project, &request).unwrap();
    let Request::Update { mut changes } = request.clone() else {
        unreachable!()
    };
    changes.push(changes[0].clone());
    assert!(matches!(
        preview(home, &project, &Request::Update { changes }),
        Err(EditError::Unsupported)
    ));
    let user = Request::Update {
        changes: vec![Change::Unset {
            layer: Layer::User,
            key: Key::DisableAllHooks,
        }],
    };
    assert!(matches!(
        preview(home, &project, &user),
        Err(EditError::UnsafePath)
    ));
    fs::write(&paths[2], format!("{CODEX}\n")).unwrap();
    assert!(matches!(
        apply(home, &project, &request, &plan.token),
        Err(EditError::Conflict)
    ));
    assert!(!home.join(".skillhub").exists());
    let path = home.join("moved");
    fs::rename(&paths[1], &path).unwrap();
    symlink(path, &paths[1]).unwrap();
    assert!(matches!(
        preview(home, &project, &request),
        Err(EditError::UnsafePath)
    ));
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), SHARED);
}

#[test]
fn damaged_records_and_wrong_workspace_cannot_restore_or_disclose_text() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, paths, request) = setup(home);
    let record = run(home, &project, &request);
    let written = contents(&paths);
    let dir = journal::directory(home, &project, false).unwrap().unwrap();
    let path = dir.join(format!("{}.json", record.id));
    let other = home.join("other");
    fs::create_dir(&other).unwrap();
    let other = Project::open(home, &other).unwrap();
    assert!(matches!(
        journal::load(&dir, &other, &record.id),
        Err(EditError::Backup)
    ));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(list(home, &project).unwrap().unreadable, 1);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let bytes = fs::read_to_string(&path).unwrap();
    fs::write(&path, bytes.replace("PRIVATE", "CHANGED")).unwrap();
    let restore = Request::Restore { id: record.id };
    assert!(matches!(
        preview(home, &project, &restore),
        Err(EditError::Backup)
    ));
    assert_eq!(list(home, &project).unwrap().unreadable, 1);
    assert_eq!(contents(&paths), written);
}

#[test]
fn reserve_recovery_slots_and_enforce_explicit_retention() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, _, request) = setup(home);
    let result = run(home, &project, &request);
    let dir = journal::directory(home, &project, false).unwrap().unwrap();
    let mut record = journal::load(&dir, &project, &result.id).unwrap();
    for _ in 1..16 {
        record.id = random_id().unwrap();
        record.save(&dir, true).unwrap();
    }
    let edit = Request::Update {
        changes: vec![Change::Set {
            layer: Layer::Project,
            key: Key::DisableAllHooks,
            value: false,
        }],
    };
    let plan = preview(home, &project, &edit).unwrap();
    assert!(matches!(
        apply(home, &project, &edit, &plan.token),
        Err(EditError::Full)
    ));
    let restored = run(home, &project, &Request::Restore { id: result.id });
    assert_eq!(restored.outcome, Outcome::Applied);
    assert_eq!(list(home, &project).unwrap().records.len(), 17);
}

#[test]
fn partially_applied_profile_preserves_prior_files_and_assignment() {
    use crate::profiles::{
        library::{self, Draft},
        sync::{self, Selection},
    };
    use serde_json::json;

    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let (project, paths, _) = setup(home);
    let mut db = library::open(home, true).unwrap();
    let tx = db.transaction().unwrap();
    let draft = Draft {
        base: None,
        document: json!({
            "schema":1,"name":"Fixture","origin":null,"items":[
                {"slot":"hooks","requires":[],"spec":{"kind":"hooks","enabled":false}},
                {"slot":"search","requires":[],"spec":{"kind":"codex","key":"web_search","value":"cached"}},
                {"slot":"duration","requires":[],"spec":{"kind":"claude","layer":"local","key":"showTurnDuration","desired":"on"}}
            ]
        }).to_string()
    };
    let review = library::review(&tx, &project, &draft).unwrap();
    let version = library::save(&tx, &project, &draft, &review.token)
        .unwrap()
        .version;
    let mut selection: Selection = serde_json::from_value(json!({
        "version":version,"targets":["codex","claude-code"],"choices":[]
    }))
    .unwrap();
    let first = sync::preview(&tx, home, &project, &selection).unwrap();
    let prior = sync::assign(&tx, home, &project, &selection, &first.token, false)
        .unwrap()
        .assignment
        .unwrap();
    selection.choices = first
        .rows
        .into_iter()
        .filter(|r| r.blocked)
        .map(|r| sync::Choice {
            slot: r.slot,
            target: r.target,
            decision: sync::Decision::Replace {},
        })
        .collect();
    let review = sync::preview(&tx, home, &project, &selection).unwrap();
    let result = sync::assign_with(
        &tx,
        home,
        &project,
        &selection,
        &review.token,
        true,
        |request, token| {
            execute(
                home,
                &project,
                request,
                token,
                Some(version.revision.clone()),
                |step, index| {
                    if step == Step::AfterWrite && index == 1 {
                        Err(EditError::Io)
                    } else {
                        Ok(())
                    }
                },
            )
        },
    )
    .unwrap();
    assert_eq!(result.files.unwrap().outcome, Outcome::RolledBack);
    assert_eq!(result.assignment.unwrap().stamp, prior.stamp);
    tx.commit().unwrap();
    drop(db);
    let db = library::open(home, false).unwrap();
    assert_eq!(
        sync::assignment(&db, &project, &version.profile)
            .unwrap()
            .unwrap()
            .stamp,
        prior.stamp
    );
    let events = sync::runs(&db, &project, &version.profile).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(
        serde_json::to_value(&events[0]).unwrap()["action"],
        "failed"
    );
    assert_eq!(contents(&paths), [SHARED, LOCAL, CODEX]);
    let journal = list(home, &project).unwrap();
    assert_eq!(journal.records[0].profile, Some(version.revision));
}
