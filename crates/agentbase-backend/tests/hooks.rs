use agentbase_backend::{
    hooks::{Base, Handler, Matcher, TargetStatus, Trigger, inspect},
    local::Project,
    registry::Runtime,
    settings::{Layer, Status},
};
use std::fs;
use tempfile::tempdir;

#[test]
fn inspect_native_and_shared_declarations_without_executing_or_exposing_them() {
    let home = tempdir().unwrap();
    let home = home.path();
    let root = home.join("sample");
    for dir in [
        root.join(".claude"),
        root.join(".codex"),
        root.join("scripts"),
        home.join(".claude"),
    ] {
        fs::create_dir_all(dir).unwrap();
    }
    let marker = home.join("must-not-run");
    fs::write(
        root.join("scripts/check.sh"),
        format!("touch {}", marker.display()),
    )
    .unwrap();
    fs::write(root.join(".claude/settings.json"), r#"{
      "hooks":{"PreToolUse":[{"matcher":"Edit|Write","hooks":[
        {"type":"command","command":"sh \"${CLAUDE_PROJECT_DIR}/scripts/check.sh\""},
        {"type":"command","command":"python3","args":["scripts/missing.py"],"if":"Read(PRIVATE_PATH)"},
        {"type":"command","command":"node ../unsafe.js"},
        {"type":"command","command":"curl https://example.invalid/PRIVATE_VALUE"},
        {"type":"http","url":"https://example.invalid/PRIVATE_VALUE"},
        {"type":"agent","prompt":"PRIVATE_VALUE"}
      ]}],"PRIVATE_FUTURE":[{"matcher":"PRIVATE_PATTERN","hooks":[{"type":"custom"}]}],
      "Stop":[42,{"hooks":123}]}
    }"#).unwrap();
    fs::write(
        root.join(".codex/hooks.json"),
        r#"{"hooks":{"SessionStart":[{"hooks":[
      {"type":"command","command":"sh \"$(git rev-parse --show-toplevel)/scripts/check.sh\""}
    ]}]}}"#,
    )
    .unwrap();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"hooks":{"Stop":[{"hooks":[
      {"type":"command","command":"sh ./scripts/check.sh"}
    ]}]}}"#,
    )
    .unwrap();
    fs::write(
        root.join(".claude/settings.local.json"),
        r#"{"hooks":{},"hooks":{}}"#,
    )
    .unwrap();
    let project = Project::open(home, &root).unwrap();
    let report = inspect(&project, home).unwrap();
    let src = &report.sources[1];
    assert_eq!(src.gaps, 2);
    assert_eq!(src.hooks.len(), 7);
    assert_eq!(src.hooks[0].trigger, Trigger::PreToolUse);
    assert_eq!(src.hooks[0].matcher, Matcher::EditOrWrite);
    let script = src.hooks[0].script.as_ref().unwrap();
    assert_eq!(script.base, Base::SessionStart);
    assert_eq!(script.status, TargetStatus::Present);
    assert_eq!(
        src.hooks[1].script.as_ref().unwrap().status,
        TargetStatus::Missing
    );
    assert_eq!(src.hooks[1].condition_tool, Some(Matcher::Read));
    assert!(!src.hooks[1].editable);
    assert!(src.hooks[2].script.is_none());
    assert!(src.hooks[3].unrecognized);
    assert_eq!(src.hooks[4].handler, Handler::Http);
    assert_eq!(src.hooks[6].trigger, Trigger::Unknown);
    assert_eq!(report.sources[0].layer, Layer::User);
    assert!(!report.sources[0].hooks[0].editable);
    assert_eq!(report.sources[2].status, Status::Ambiguous);
    assert_eq!(report.sources[3].status, Status::Missing);
    assert_eq!(report.sources[4].runtime, Runtime::Codex);
    assert_eq!(
        report.sources[4].hooks[0].script.as_ref().unwrap().base,
        Base::GitRoot
    );
    let public = serde_json::to_string(&report).unwrap();
    for private in [
        "PRIVATE",
        "touch",
        "curl",
        "example.invalid",
        "unsafe.js",
        "rev-parse",
    ] {
        assert!(!public.contains(private));
    }
    assert!(!marker.exists());
}

#[cfg(target_os = "linux")]
mod writes {
    use super::*;
    use agentbase_backend::{
        edits::{self, Edit, EditError},
        hooks::{
            Interpreter,
            edit::{Draft, Mutation},
        },
        settings::Key,
    };
    use std::path::Path;

    fn select(home: &Path, project: &Project, change: Mutation) -> Edit {
        let revision = inspect(project, home).unwrap().sources[1]
            .revision
            .clone()
            .unwrap();
        Edit::Hook {
            layer: Layer::Project,
            revision,
            change,
        }
    }

    fn apply(home: &Path, project: &Project, edit: &Edit) -> edits::BackupInfo {
        let preview = edits::preview(home, project, edit).unwrap();
        edits::apply(home, project, edit, &preview.token).unwrap()
    }

    fn add(path: &str) -> Mutation {
        Mutation::Add {
            trigger: Trigger::PreToolUse,
            matcher: Matcher::Bash,
            script: Draft {
                interpreter: Interpreter::Sh,
                path: path.to_owned(),
            },
        }
    }

    #[test]
    fn add_change_disable_enable_remove_and_restore_with_competing_script_edits() {
        let temp = tempdir().unwrap();
        let home = temp.path();
        let root = home.join("repo");
        let settings = root.join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::create_dir(root.join("scripts")).unwrap();
        let script = root.join("scripts/one.sh");
        fs::write(&script, "exit 0").unwrap();
        fs::write(root.join("scripts/two.py"), "pass").unwrap();
        let original = "{\r\n // untouched\r\n \"additional\": [10,20], \r\n}\r\n";
        fs::write(&settings, original).unwrap();
        let project = Project::open(home, &root).unwrap();
        for path in [
            "../escape.sh",
            "scripts/no.sh",
            "/tmp/run.sh",
            "a; touch evil.sh",
            "scripts/two.py",
        ] {
            let edit = select(home, &project, add(path));
            assert!(matches!(
                edits::preview(home, &project, &edit),
                Err(EditError::Script)
            ));
        }
        std::os::unix::fs::symlink(&script, root.join("scripts/alias.sh")).unwrap();
        let link = select(home, &project, add("scripts/alias.sh"));
        assert!(edits::preview(home, &project, &link).is_err());
        let create = select(home, &project, add("scripts/one.sh"));
        let plan = edits::preview(home, &project, &create).unwrap();
        fs::write(&script, "exit 1").unwrap();
        assert!(matches!(
            edits::apply(home, &project, &create, &plan.token),
            Err(EditError::Conflict)
        ));
        assert_eq!(fs::read_to_string(&settings).unwrap(), original);
        let created = apply(home, &project, &create);
        let get = || inspect(&project, home).unwrap().sources[1].hooks.clone();
        assert_eq!(get()[0].trigger, Trigger::PreToolUse);
        assert_eq!(get()[0].matcher, Matcher::Bash);
        assert_eq!(get()[0].script.as_ref().unwrap().path, "scripts/one.sh");
        let edit = select(
            home,
            &project,
            Mutation::Change {
                id: get()[0].id.clone(),
                script: Draft {
                    interpreter: Interpreter::Python3,
                    path: "scripts/two.py".to_string(),
                },
            },
        );
        let changed = apply(home, &project, &edit);
        assert_eq!(get()[0].script.as_ref().unwrap().path, "scripts/two.py");
        let mut copies = vec![created.id, changed.id];
        for value in [true, false] {
            let toggle = Edit::Set {
                layer: Layer::Project,
                key: Key::DisableAllHooks,
                value,
            };
            copies.push(apply(home, &project, &toggle).id);
            assert_eq!(get().len(), 1);
        }
        let remove = select(
            home,
            &project,
            Mutation::Remove {
                id: get()[0].id.clone(),
            },
        );
        copies.push(apply(home, &project, &remove).id);
        assert!(get().is_empty());
        assert!(
            fs::read_to_string(&settings)
                .unwrap()
                .ends_with(&original[1..])
        );
        for backup in copies.into_iter().rev() {
            apply(
                home,
                &project,
                &Edit::Restore {
                    layer: Layer::Project,
                    backup,
                },
            );
        }
        assert_eq!(fs::read_to_string(&settings).unwrap(), original);
    }

    #[test]
    fn remove_from_commented_arrays_without_losing_neighbor_fields() {
        let temp = tempdir().unwrap();
        let home = temp.path();
        let root = home.join("repo");
        let settings = root.join(".claude/settings.local.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let project = Project::open(home, &root).unwrap();
        for handlers in [
            r#"{"type":"command","command":"sh ./check.sh"} /* , */, {"type":"prompt","prompt":"hidden"}"#,
            r#"{"type":"prompt","prompt":"hidden"} /* , */, {"type":"command","command":"sh ./check.sh"}"#,
            r#"{"type":"prompt","prompt":"hidden"} /* , */, {"type":"command","command":"sh ./check.sh"},"#,
        ] {
            let original = format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{handlers}]}}]}}}}"#);
            fs::write(&settings, &original).unwrap();
            let report = inspect(&project, home).unwrap();
            let src = &report.sources[2];
            let id = src.hooks.iter().find(|h| h.editable).unwrap().id.clone();
            let edit = Edit::Hook {
                layer: Layer::Local,
                revision: src.revision.clone().unwrap(),
                change: Mutation::Remove { id },
            };
            apply(home, &project, &edit);
            let text = fs::read_to_string(&settings).unwrap();
            assert!(text.contains("/* , */"));
            assert!(text.contains("hidden"));
            assert!(!text.contains("check.sh"));
            assert_eq!(inspect(&project, home).unwrap().sources[2].hooks.len(), 1);
        }
    }
}
