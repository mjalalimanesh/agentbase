use agentbase_backend::{
    codex::{self, Field, Value},
    hooks,
    local::Project,
    settings::{Layer, Status},
};
use std::fs;
use tempfile::tempdir;

#[test]
fn custom_home_overrides_trust_gaps_and_profiles_are_explicit() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let root = home.join("repo");
    let override_dir = home.join("custom");
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::create_dir_all(&override_dir).unwrap();
    fs::write(home.join(".codex/config.toml"), "invalid").unwrap();
    fs::write(
        override_dir.join("config.toml"),
        r#"
sandbox_mode="workspace-write"
approval_policy="on-request"
web_search="cached"
[features]
hooks=true
[mcp_servers.PRIVATE_NAME]
command="PRIVATE_COMMAND"
"#,
    )
    .unwrap();
    fs::write(override_dir.join("hooks.json"), "{}").unwrap();
    let file = root.join(".codex/config.toml");
    fs::write(
        &file,
        r#"
approval_policy="never"
web_search=123
[sandbox_workspace_write]
network_access=true
writable_roots=["/PRIVATE_PATH"]
"#,
    )
    .unwrap();
    let mut project = Project::open(home, &root).unwrap();
    project.codex_home = Some(override_dir);
    let report = codex::inspect(&project, home).unwrap();
    assert_eq!(report.sources[0].status, Status::Parsed);
    assert_eq!(report.sources[0].mcp_count, Some(1));
    assert_eq!(report.sources[1].extra_roots, Some(1));
    let get = |key| report.resolutions.iter().find(|r| r.key == key).unwrap();
    assert_eq!(get(Field::Sandbox).winner, Some(Layer::User));
    assert_eq!(get(Field::Approvals).winner, Some(Layer::Project));
    assert!(get(Field::Approvals).conflict);
    assert_eq!(get(Field::Network).value, Some(Value::Enabled));
    assert_eq!(get(Field::Search).winner, None);
    assert!(get(Field::Search).incomplete);
    assert!(get(Field::Hooks).value == Some(Value::Enabled));
    assert_eq!(
        hooks::inspect(&project, home).unwrap().sources[3].status,
        Status::Parsed
    );
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    fs::write(&file, "default_permissions = 'PRIVATE_PROFILE'").unwrap();
    let report = codex::inspect(&project, home).unwrap();
    assert!(report.mixed_permissions);
    assert_eq!(report.resolutions[0].winner, None);
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("PRIVATE_PROFILE")
    );
    fs::write(&file, "web_search='live'\nweb_search='cached'").unwrap();
    let report = codex::inspect(&project, home).unwrap();
    assert_eq!(report.sources[1].status, Status::Invalid);
    assert!(
        report
            .resolutions
            .iter()
            .all(|r| r.incomplete && !r.editable && r.value.is_none())
    );
}

#[cfg(target_os = "linux")]
#[test]
fn toml_span_preserves_comments_crlf_unmodeled_data_and_exact_rollback() {
    use agentbase_backend::edits::{self, Edit, EditError};
    let dir = tempdir().unwrap();
    let home = dir.path();
    let root = home.join("repo");
    fs::create_dir_all(root.join(".codex")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    let file = root.join(".codex/config.toml");
    let user = home.join(".codex/config.toml");
    let text = "# test Δ\r\nweb_search = 'live' # review\r\napproval_policy = 'never'\r\n[sandbox_workspace_write]\r\nnetwork_access   = false # inline\r\n[other]\r\nname='PRIVATE_FIELD'\r\n";
    fs::write(&file, text).unwrap();
    let project = Project::open(home, &root).unwrap();
    let revision = codex::inspect(&project, home).unwrap().sources[1]
        .revision
        .clone()
        .unwrap();
    for (key, value, old, new) in [
        (Field::Network, Value::Enabled, "false", "true"),
        (
            Field::Approvals,
            Value::OnRequest,
            "'never'",
            "\"on-request\"",
        ),
        (Field::Search, Value::Disabled, "'live'", "\"disabled\""),
    ] {
        let edit = Edit::Codex {
            key,
            value,
            revision: revision.clone(),
        };
        let stale = edits::preview(home, &project, &edit).unwrap();
        fs::write(&user, format!("# {key:?}")).unwrap();
        assert!(matches!(
            edits::apply(home, &project, &edit, &stale.token),
            Err(EditError::Conflict)
        ));
        let plan = edits::preview(home, &project, &edit).unwrap();
        assert_eq!(plan.path, ".codex/config.toml");
        let copy = edits::apply(home, &project, &edit, &plan.token).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            text.replacen(old, new, 1)
        );
        let undo = Edit::Restore {
            layer: Layer::Project,
            backup: copy.id,
        };
        let plan = edits::preview(home, &project, &undo).unwrap();
        edits::apply(home, &project, &undo, &plan.token).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }
    let bad = Edit::Codex {
        key: Field::Approvals,
        value: Value::Live,
        revision,
    };
    assert!(matches!(
        edits::preview(home, &project, &bad),
        Err(EditError::Unsupported)
    ));
    assert!(
        !serde_json::to_string(&edits::list(home, &project).unwrap())
            .unwrap()
            .contains("PRIVATE")
    );
}
