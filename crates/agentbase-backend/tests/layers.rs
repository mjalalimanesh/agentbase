use agentbase_backend::{
    layers::{self, Integration, Resolution, Value},
    local::Project,
    registry::Runtime,
    settings::Status,
};
use std::{fs, path::Path};

fn put(dir: &Path, path: &str, body: &str) {
    let file = dir.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, body).unwrap();
}

fn find<'a>(report: &'a Integration, key: &str) -> &'a Resolution {
    report.resolutions.iter().find(|r| r.key == key).unwrap()
}

#[test]
fn pi_override_and_trust_are_separate_from_local_project_values() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    let custom = home.join("PRIVATE_ROOT");
    put(
        home,
        ".pi/agent/settings.json",
        r#"{"hideThinkingBlock":true,"defaultProjectTrust":"always"}"#,
    );
    put(
        &custom,
        "settings.json",
        r#"{"defaultProjectTrust":"ask","compaction":{"enabled":true},"apiKey":"PRIVATE_VALUE"}"#,
    );
    put(
        &root,
        ".pi/settings.json",
        r#"{"defaultProjectTrust":"always","compaction":{"enabled":false},"hideThinkingBlock":"PRIVATE_VALUE"}"#,
    );
    let project = Project::open(home, &root).unwrap();
    let report = layers::inspect(&project, home, Some(&custom)).unwrap();
    assert_eq!(report.unsupported.len(), 13);
    let pi = report
        .integrations
        .iter()
        .find(|r| r.runtime == Runtime::Pi)
        .unwrap();
    let trust = find(pi, "defaultProjectTrust");
    assert_eq!(trust.value, Some(Value::Ask));
    assert_eq!(
        trust.winner.as_deref(),
        Some("$PI_CODING_AGENT_DIR/settings.json")
    );
    assert!(!trust.conflict);
    assert_eq!(find(pi, "compaction.enabled").value, Some(Value::False));
    assert!(find(pi, "compaction.enabled").conflict);
    assert!(find(pi, "hideThinkingBlock").incomplete);
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    let default = layers::inspect(&project, home, None).unwrap();
    assert_eq!(
        find(&default.integrations[1], "defaultProjectTrust").value,
        Some(Value::Always)
    );
    assert_eq!(
        find(&default.integrations[1], "hideThinkingBlock").value,
        None
    );
}

#[test]
fn resolution_handles_ordered_files_level_collisions_duplicates_and_opaque_parents() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    put(
        home,
        ".config/opencode/opencode.json",
        r#"{"snapshots":true,"update":"disable","compaction":{"auto":false}}"#,
    );
    put(
        &root,
        "opencode.jsonc",
        "// comment\n{\"snapshots\":false,\"update\":\"auto\",}",
    );
    put(&root, ".opencode/opencode.json", r#"{"snapshots":true}"#);
    put(
        home,
        ".gemini/settings.json",
        r#"{"security":{"disableYoloMode":true},"tools":{"sandboxNetworkAccess":false}}"#,
    );
    put(
        &root,
        ".gemini/settings.json",
        r#"{"security":123,"tools":{"sandboxNetworkAccess":true},"general":{"checkpointing":{"enabled":false}}}"#,
    );
    let project = Project::open(home, &root).unwrap();
    let scan = || layers::inspect(&project, home, None).unwrap();
    let report = scan();
    let open = &report.integrations[0];
    assert!(open.sources[3].extended_syntax);
    assert_eq!(
        find(open, "snapshots").winner.as_deref(),
        Some(".opencode/opencode.json")
    );
    assert!(find(open, "snapshots").conflict);
    assert_eq!(find(open, "update").value, Some(Value::Disable));
    assert_eq!(find(open, "compaction.auto").value, Some(Value::False));
    let gemini = &report.integrations[2];
    assert_eq!(
        find(gemini, "general.checkpointing.enabled").value,
        Some(Value::False)
    );
    assert_eq!(find(gemini, "security.disableYoloMode").value, None);
    assert!(find(gemini, "security.disableYoloMode").incomplete);
    assert_eq!(
        find(gemini, "tools.sandboxNetworkAccess").value,
        Some(Value::True)
    );
    assert!(find(gemini, "tools.sandboxNetworkAccess").conflict);
    put(&root, ".opencode/opencode.jsonc", r#"{"snapshots":false}"#);
    put(&root, ".gemini/settings.json", r#"{"tools":{},"tools":{}}"#);
    let report = scan();
    assert_eq!(find(&report.integrations[0], "snapshots").winner, None);
    assert!(find(&report.integrations[0], "snapshots").incomplete);
    assert_eq!(report.integrations[2].sources[1].status, Status::Ambiguous);
    assert!(find(&report.integrations[2], "tools.sandboxNetworkAccess").incomplete);
    #[cfg(unix)]
    {
        let file = root.join(".gemini/settings.json");
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(home.join(".gemini/settings.json"), &file).unwrap();
        assert_eq!(scan().integrations[2].sources[1].status, Status::Unreadable);
    }
}
