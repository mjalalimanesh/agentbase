use agentbase_backend::{
    local::Project,
    settings::{Key, Layer, Policy, Status, ToolClass, inspect},
};
use std::{fs, path::Path};

fn write(path: &Path, data: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

#[test]
fn explain_all_three_layers_with_unknowns_and_a_stricter_rule() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("workspace");
    let project_file = root.join(".claude/settings.json");
    let local_file = root.join(".claude/settings.local.json");
    write(
        &home.path().join(".claude/settings.json"),
        r#"{
        "disableAllHooks": true, "permissions": {"deny": ["Bash"]},
        "env": {"EXAMPLE": "fixture-private"}
    }"#,
    );
    write(
        &project_file,
        r#"{
        "disableAllHooks": false,
        "permissions": {"allow": ["Bash", "Read(/fixture-private/**)", "mcp__fixture__tool"]}
    }"#,
    );
    let project = Project::open(home.path(), &root).unwrap();
    let report = || inspect(&project, home.path()).unwrap();
    let current = report();
    assert_eq!(current.sources[2].status, Status::Missing);
    assert_eq!(current.resolutions[0].key, Key::DisableAllHooks);
    assert_eq!(current.resolutions[0].winner, Some(Layer::Project));
    assert_eq!(current.resolutions[0].value, Some(false));
    assert!(current.resolutions[0].conflict);
    let deny = current.sources[0].rules.first().unwrap();
    assert_eq!(deny.policy, Policy::Deny);
    assert!(deny.broad);
    let allow = current.sources[1]
        .rules
        .iter()
        .find(|r| r.tool == ToolClass::Shell)
        .unwrap();
    assert_eq!(allow.id, deny.id);
    let wire = serde_json::to_string(&current).unwrap();
    assert!(!wire.contains("fixture-private") && !wire.contains("fixture__tool"));

    write(&local_file, r#"{/*local*/"disableAllHooks":true,}"#);
    let local = report();
    assert_eq!(local.resolutions[0].winner, Some(Layer::Local));
    assert_eq!(local.resolutions[0].value, Some(true));
    assert!(local.sources[2].extended_syntax);
    for (text, expected) in [
        (r#"{"disableAllHooks":1}"#, Status::Invalid),
        (
            r#"{"disableAllHooks":false,"disableAllHooks":true}"#,
            Status::Ambiguous,
        ),
        (r#"{"permissions":{"allow":false}}"#, Status::Invalid),
        ("{", Status::Invalid),
    ] {
        write(&local_file, text);
        let invalid = report();
        assert_eq!(invalid.sources[2].status, expected);
        assert!(invalid.resolutions[0].incomplete);
        assert_eq!(invalid.resolutions[0].value, None);
        assert_eq!(invalid.resolutions[0].winner, None);
    }
}

#[test]
#[cfg(unix)]
fn links_in_any_component_are_not_settings_evidence() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("workspace");
    fs::create_dir(&root).unwrap();
    write(
        &home.path().join("other/settings.json"),
        r#"{"disableAllHooks":true}"#,
    );
    std::os::unix::fs::symlink(home.path().join("other"), root.join(".claude")).unwrap();
    let project = Project::open(home.path(), &root).unwrap();
    let report = inspect(&project, home.path()).unwrap();
    assert_eq!(report.sources[1].status, Status::Unreadable);
    assert!(report.resolutions[0].incomplete);
}
