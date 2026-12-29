#![cfg(target_os = "linux")]
use agentbase_backend::{
    edits::{Edit, EditError, apply, list, preview},
    local::Project,
    settings::{Key, Layer},
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};
use tempfile::tempdir;

const ORIGINAL: &str = "{\r\n  // keep this comment\r\n  \"other\": {\"secret\":\"PRIVATE_FIXTURE\"},\r\n  \"showTurnDuration\" : true,\r\n}\r\n";
fn setup(home: &Path) -> (Project, PathBuf, Edit) {
    let root = home.join("project");
    let file = root.join(".claude/settings.local.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, ORIGINAL).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let edit = Edit::Set {
        layer: Layer::Local,
        key: Key::ShowTurnDuration,
        value: false,
    };
    (Project::open(home, &root).unwrap(), file, edit)
}

#[test]
fn preview_is_passive_backup_is_private_and_undo_is_byte_exact() {
    let home = tempdir().unwrap();
    let home = home.path();
    let (project, file, edit) = setup(home);
    let plan = preview(home, &project, &edit).unwrap();
    assert!(
        !serde_json::to_string(&plan)
            .unwrap()
            .contains("PRIVATE_FIXTURE")
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), ORIGINAL);
    assert!(list(home, &project).unwrap().is_empty());
    assert!(!home.join(".skillhub").exists());
    let saved = apply(home, &project, &edit, &plan.token).unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        ORIGINAL.replacen("true", "false", 1)
    );
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o640
    );
    let backups = list(home, &project).unwrap();
    assert_eq!(backups.len(), 1);
    assert!(
        !serde_json::to_string(&backups)
            .unwrap()
            .contains("PRIVATE_FIXTURE")
    );
    let dir = home
        .join(".skillhub/agentbase")
        .join(project.workspace.resource("storage/v1").as_str())
        .join("recovery");
    assert_eq!(
        fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let backup = dir.join(format!("{}.json", saved.id));
    assert_eq!(
        fs::metadata(&backup).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(matches!(
        preview(home, &project, &edit),
        Err(EditError::NoChange)
    ));
    let restore = Edit::Restore {
        layer: Layer::Local,
        backup: saved.id,
    };
    let plan = preview(home, &project, &restore).unwrap();
    apply(home, &project, &restore, &plan.token).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), ORIGINAL);
    assert_eq!(list(home, &project).unwrap().len(), 2);
    assert!(matches!(
        preview(home, &project, &restore),
        Err(EditError::Conflict)
    ));
}

#[test]
fn stale_previews_other_layers_and_edits_after_backup_are_protected() {
    let home = tempdir().unwrap();
    let home = home.path();
    let (project, file, edit) = setup(home);
    let stale = preview(home, &project, &edit).unwrap();
    fs::write(project.root.join(".claude/settings.json"), "{}").unwrap();
    assert!(matches!(
        apply(home, &project, &edit, &stale.token),
        Err(EditError::Conflict)
    ));
    let current = preview(home, &project, &edit).unwrap();
    fs::write(&file, format!("{ORIGINAL}\n")).unwrap();
    assert!(matches!(
        apply(home, &project, &edit, &current.token),
        Err(EditError::Conflict)
    ));
    let add = Edit::Set {
        layer: Layer::Local,
        key: Key::DisableAllHooks,
        value: true,
    };
    let plan = preview(home, &project, &add).unwrap();
    let backup = apply(home, &project, &add, &plan.token).unwrap();
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("\"disableAllHooks\": true")
    );
    let restore = Edit::Restore {
        layer: Layer::Local,
        backup: backup.id,
    };
    let undo = preview(home, &project, &restore).unwrap();
    fs::write(&file, "{\"new\":1}").unwrap();
    assert!(matches!(
        apply(home, &project, &restore, &undo.token),
        Err(EditError::Conflict)
    ));
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"new\":1}");
}

#[test]
fn aliases_unsafe_backups_and_the_user_scope_are_rejected() {
    let home = tempdir().unwrap();
    let home = home.path();
    let (project, file, edit) = setup(home);
    let global = Edit::Set {
        layer: Layer::User,
        key: Key::DisableAllHooks,
        value: true,
    };
    assert!(matches!(
        preview(home, &project, &global),
        Err(EditError::UnsafePath)
    ));
    let reviewed = preview(home, &project, &edit).unwrap();
    let target = home.join("elsewhere");
    fs::rename(&file, &target).unwrap();
    symlink(&target, &file).unwrap();
    assert!(matches!(
        apply(home, &project, &edit, &reviewed.token),
        Err(EditError::UnsafePath)
    ));
    fs::remove_file(&file).unwrap();
    fs::hard_link(&target, &file).unwrap();
    assert!(matches!(
        preview(home, &project, &edit),
        Err(EditError::UnsafePath)
    ));
    fs::remove_file(&file).unwrap();
    fs::rename(&target, &file).unwrap();
    symlink(project.root.clone(), home.join(".skillhub")).unwrap();
    let reviewed = preview(home, &project, &edit).unwrap();
    assert!(apply(home, &project, &edit, &reviewed.token).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), ORIGINAL);
    assert!(!project.root.join("agentbase").exists());
}

#[test]
fn tampered_recovery_copy_and_cross_source_restore_are_rejected() {
    let home = tempdir().unwrap();
    let home = home.path();
    let (project, file, edit) = setup(home);
    let saved = apply(
        home,
        &project,
        &edit,
        &preview(home, &project, &edit).unwrap().token,
    )
    .unwrap();
    let dir = home
        .join(".skillhub/agentbase")
        .join(project.workspace.resource("storage/v1").as_str())
        .join("recovery");
    let path = dir.join(format!("{}.json", saved.id));
    fs::copy(&file, project.root.join(".claude/settings.json")).unwrap();
    let wrong = Edit::Restore {
        layer: Layer::Project,
        backup: saved.id.clone(),
    };
    assert!(matches!(
        preview(home, &project, &wrong),
        Err(EditError::Conflict)
    ));
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replace("PRIVATE_FIXTURE", "other")).unwrap();
    let restore = Edit::Restore {
        layer: Layer::Local,
        backup: saved.id,
    };
    assert!(matches!(
        preview(home, &project, &restore),
        Err(EditError::Backup)
    ));
}

#[test]
fn bound_copies_and_delete_only_the_selected_one() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let (project, file, _) = setup(home);
    let mut ids = vec![];
    for index in 0..23 {
        let edit = Edit::Set {
            layer: Layer::Local,
            key: Key::ShowTurnDuration,
            value: index % 2 == 1,
        };
        let plan = preview(home, &project, &edit).unwrap();
        ids.push(apply(home, &project, &edit, &plan.token).unwrap().id);
    }
    let copies = list(home, &project).unwrap();
    assert_eq!(copies.len(), 20);
    assert!(copies.iter().any(|c| c.id == ids[22]));
    let before = fs::read(&file).unwrap();
    use agentbase_backend::edits::delete;
    assert!(delete(home, &project, "../settings").is_err());
    delete(home, &project, &ids[22]).unwrap();
    assert!(delete(home, &project, &ids[22]).is_err());
    assert_eq!(list(home, &project).unwrap().len(), 19);
    assert_eq!(fs::read(file).unwrap(), before);
}

fn perform(home: &Path, project: &Project, request: &Edit) -> String {
    let preview = preview(home, project, request).unwrap();
    apply(home, project, request, &preview.token).unwrap().id
}

#[test]
fn reconcile_preserves_outside_changes_and_rejects_concurrent_updates() {
    let root = tempdir().unwrap();
    let home = root.path();
    let (project, file, edit) = setup(home);
    let backup = perform(home, &project, &edit);
    let undo = Edit::Reconcile {
        layer: Layer::Local,
        backup,
    };
    let external = ORIGINAL
        .replace("PRIVATE_FIXTURE", "NEW_PRIVATE")
        .replace("true", "false");
    fs::write(&file, &external).unwrap();
    let plan = preview(home, &project, &undo).unwrap();
    assert!(
        !serde_json::to_string(&plan)
            .unwrap()
            .contains("NEW_PRIVATE")
    );
    let external = format!("{external}\n");
    fs::write(&file, &external).unwrap();
    assert!(matches!(
        apply(home, &project, &undo, &plan.token),
        Err(EditError::Conflict)
    ));
    assert_eq!(fs::read_to_string(&file).unwrap(), external);
    let redo = perform(home, &project, &undo);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        external.replace("false", "true")
    );
    assert!(matches!(
        preview(home, &project, &undo),
        Err(EditError::Diverged)
    ));
    perform(
        home,
        &project,
        &Edit::Restore {
            layer: Layer::Local,
            backup: redo,
        },
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), external);
    let add = Edit::Set {
        layer: Layer::Local,
        key: Key::SpinnerTipsEnabled,
        value: true,
    };
    let backup = perform(home, &project, &add);
    let after = fs::read_to_string(&file)
        .unwrap()
        .replace("true,", "true /* , keep */,");
    fs::write(&file, after).unwrap();
    perform(
        home,
        &project,
        &Edit::Reconcile {
            layer: Layer::Local,
            backup,
        },
    );
    let current = fs::read_to_string(&file).unwrap();
    assert!(current.contains("/* , keep */"));
    assert!(current.contains("NEW_PRIVATE"));
    assert!(!current.contains("spinnerTipsEnabled"));
}

#[test]
fn reconcile_toml_preserves_exact_old_quoting_and_new_comments() {
    use agentbase_backend::codex::{self, Field, Value};
    let root = tempdir().unwrap();
    let home = root.path();
    let (project, _, _) = setup(home);
    let file = project.root.join(codex::PROJECT_PATH);
    fs::create_dir(file.parent().unwrap()).unwrap();
    fs::write(&file, "web_search='cached'\r\n").unwrap();
    let revision = codex::inspect(&project, home).unwrap().sources[1]
        .revision
        .clone()
        .unwrap();
    let backup = perform(
        home,
        &project,
        &Edit::Codex {
            revision,
            key: Field::Search,
            value: Value::Disabled,
        },
    );
    let undo = Edit::Reconcile {
        layer: Layer::Project,
        backup,
    };
    let manual = "web_search=\"live\" # newer\n";
    fs::write(&file, manual).unwrap();
    assert!(matches!(
        preview(home, &project, &undo),
        Err(EditError::Diverged)
    ));
    fs::write(&file, manual.replace("live", "disabled")).unwrap();
    perform(home, &project, &undo);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "web_search='cached' # newer\n"
    );
}

#[test]
fn reconcile_hooks_retains_other_fields_and_declines_a_changed_group() {
    use agentbase_backend::hooks::{
        self, Interpreter, Matcher, Trigger,
        edit::{Draft, Mutation},
    };
    let root = tempdir().unwrap();
    let home = root.path();
    let (project, file, _) = setup(home);
    fs::write(project.root.join("example.sh"), "exit 0").unwrap();
    let revision = hooks::inspect(&project, home)
        .unwrap()
        .sources
        .iter()
        .find(|s| s.layer == Layer::Local)
        .unwrap()
        .revision
        .clone()
        .unwrap();
    let hook = Edit::Hook {
        layer: Layer::Local,
        revision,
        change: Mutation::Add {
            trigger: Trigger::Stop,
            matcher: Matcher::Any,
            script: Draft {
                interpreter: Interpreter::Sh,
                path: "example.sh".to_string(),
            },
        },
    };
    let backup = perform(home, &project, &hook);
    let undo = Edit::Reconcile {
        layer: Layer::Local,
        backup,
    };
    let written = fs::read_to_string(&file).unwrap();
    fs::write(&file, written.replace("Stop", "SessionStart")).unwrap();
    assert!(matches!(
        preview(home, &project, &undo),
        Err(EditError::Diverged)
    ));
    fs::write(&file, written.replace("other", "different")).unwrap();
    let redo = perform(home, &project, &undo);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        ORIGINAL.replace("other", "different")
    );
    fs::write(&file, ORIGINAL.replace("other", "another")).unwrap();
    let redo = Edit::Reconcile {
        layer: Layer::Local,
        backup: redo,
    };
    fs::write(project.root.join("example.sh"), "exit 1").unwrap();
    assert!(matches!(
        preview(home, &project, &redo),
        Err(EditError::Conflict)
    ));
    fs::write(project.root.join("example.sh"), "exit 0").unwrap();
    perform(home, &project, &redo);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        written.replace("other", "another")
    );
}
