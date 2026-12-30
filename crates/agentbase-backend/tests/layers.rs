use agentbase_backend::{
    layers::{self, Integration, Resolution, Roots, Value},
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
    let report = layers::inspect(
        &project,
        home,
        &Roots {
            pi: Some(custom),
            ..Roots::default()
        },
    )
    .unwrap();
    assert_eq!(report.integrations.len(), 16);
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
    let default = layers::inspect(&project, home, &Roots::default()).unwrap();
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
    let scan = || layers::inspect(&project, home, &Roots::default()).unwrap();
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

fn get(report: &layers::Report, runtime: Runtime) -> &Integration {
    report
        .integrations
        .iter()
        .find(|a| a.runtime == runtime)
        .unwrap()
}

#[test]
fn every_registered_runtime_has_exactly_one_explained_settings_surface() {
    use agentbase_backend::registry::{Family, REGISTRY};
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    fs::create_dir(&root).unwrap();
    let project = Project::open(home, &root).unwrap();
    let report = layers::inspect(&project, home, &Roots::default()).unwrap();
    for entry in REGISTRY {
        let rows: Vec<_> = report
            .integrations
            .iter()
            .filter(|a| a.runtime == entry.id)
            .collect();
        if matches!(entry.id, Runtime::Codex | Runtime::ClaudeCode) {
            // Separate editable reports.
            assert!(entry.read.contains(&Family::Settings));
            assert!(rows.is_empty());
            continue;
        }
        assert_eq!(rows.len(), 1);
        let row = rows[0];
        assert!(!row.sources.is_empty());
        assert!(row.sources.iter().all(|s| s.status == Status::Missing));
        assert!(row.sources.windows(2).all(|w| w[0].priority < w[1].priority
            || (w[0].priority == w[1].priority && w[0].layer == w[1].layer)));
        assert_eq!(
            entry.read.contains(&Family::SettingsSources),
            row.resolutions.is_empty()
        );
        assert_eq!(
            entry.read.contains(&Family::Settings),
            !row.resolutions.is_empty()
        );
        assert!(
            row.resolutions
                .iter()
                .all(|r| r.winner.is_none() && r.value.is_none() && !r.incomplete)
        );
    }
}

#[test]
fn copilot_personal_overrides_win_only_for_repository_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    let private = home.join("PRIVATE-copilot");
    put(
        home,
        ".copilot/settings.json",
        r#"{"disableAllHooks":true,"storeTokenPlaintext":true}"#,
    );
    put(
        &private,
        "settings.json",
        r#"{"includeCoAuthoredBy":true,"shellShortcut":true,"storeTokenPlaintext":false}"#,
    );
    put(
        &root,
        ".github/copilot/settings.json",
        r#"{"disableAllHooks":true,"includeCoAuthoredBy":false,"shellShortcut":false}"#,
    );
    let local = ".github/copilot/settings.local.json";
    put(
        &root,
        local,
        "// local\n{\"disableAllHooks\":false,\"storeTokenPlaintext\":true}",
    );
    let project = Project::open(home, &root).unwrap();
    let roots = Roots {
        copilot: Some(private),
        ..Roots::default()
    };
    let scan = || layers::inspect(&project, home, &roots).unwrap();
    let report = scan();
    let cp = get(&report, Runtime::GithubCopilot);
    let disable = find(cp, "disableAllHooks");
    assert_eq!(disable.value, Some(Value::False));
    assert_eq!(disable.winner.as_deref(), Some(local));
    assert!(disable.conflict);
    assert_eq!(
        cp.sources[2].layer,
        agentbase_backend::settings::Layer::Local
    );
    assert_eq!(find(cp, "includeCoAuthoredBy").value, Some(Value::False));
    let password = find(cp, "storeTokenPlaintext");
    assert_eq!(password.value, Some(Value::False));
    assert_eq!(
        password.winner.as_deref(),
        Some("$COPILOT_HOME/settings.json")
    );
    assert!(!password.conflict);
    assert_eq!(find(cp, "shellShortcut").value, Some(Value::True));
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    put(
        &root,
        local,
        r#"{"disableAllHooks":true,"disableAllHooks":false}"#,
    );
    let report = scan();
    let cp = get(&report, Runtime::GithubCopilot);
    assert_eq!(cp.sources[2].status, Status::Ambiguous);
    assert!(find(cp, "includeCoAuthoredBy").incomplete);
    assert_eq!(find(cp, "disableAllHooks").winner, None);
    assert_eq!(find(cp, "shellShortcut").value, Some(Value::True));
    let invalid = Roots {
        copilot: Some("relative".into()),
        ..Roots::default()
    };
    let report = layers::inspect(&project, home, &invalid).unwrap();
    assert_eq!(
        get(&report, Runtime::GithubCopilot).sources[0].status,
        Status::Unreadable
    );
}

#[test]
fn amp_uses_literal_keys_while_zed_project_values_leave_scope_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    put(
        home,
        ".config/amp/settings.jsonc",
        r#"{"amp.runner.env.enabled":false,"amp.skills.disableClaudeCodeSkills":false,}"#,
    );
    put(
        &root,
        ".amp/settings.json",
        r#"{"amp.runner.env.enabled":true,"amp.skills.disableClaudeCodeSkills":true,"amp":{"skills":{"disableGlobalAgentsSkills":true}}}"#,
    );
    put(
        home,
        ".config/zed/settings.json",
        r#"{"trust_all_worktrees":false,"agent":{"tool_permissions":{"default":"confirm"},"auto_compact":{"enabled":false}}}"#,
    );
    put(
        &root,
        ".zed/settings.json",
        r#"{"agent":{"tool_permissions":{"default":"allow"}}}"#,
    );
    let project = Project::open(home, &root).unwrap();
    let scan = || layers::inspect(&project, home, &Roots::default()).unwrap();
    let report = scan();
    let amp = get(&report, Runtime::Amp);
    assert_eq!(
        find(amp, "amp.runner.env.enabled").value,
        Some(Value::False)
    );
    let skills = find(amp, "amp.skills.disableClaudeCodeSkills");
    assert_eq!(skills.value, Some(Value::True));
    assert!(skills.conflict);
    assert_eq!(
        find(amp, "amp.skills.disableGlobalAgentsSkills").value,
        None
    );
    let zed = get(&report, Runtime::Zed);
    let permissions = find(zed, "agent.tool_permissions.default");
    assert_eq!(
        zed.sources[1].values["agent.tool_permissions.default"],
        Value::Allow
    );
    assert!(permissions.conflict && permissions.incomplete && permissions.winner.is_none());
    assert_eq!(
        find(zed, "agent.auto_compact.enabled").value,
        Some(Value::False)
    );
    put(&root, ".amp/settings.jsonc", "{}");
    let report = scan();
    let amp = get(&report, Runtime::Amp);
    assert!(find(amp, "amp.skills.disableClaudeCodeSkills").incomplete);
    assert_eq!(
        find(amp, "amp.runner.env.enabled").value,
        Some(Value::False)
    );
}

#[test]
fn scalar_projection_in_yaml_toml_and_strict_json_never_exposes_unknown_text() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    fs::create_dir(&root).unwrap();
    let hermes = home.join("PRIVATE-home");
    put(
        &hermes,
        "config.yaml",
        "approvals:\n  mode: smart\n  single_query_mode: deny\n  cron_mode: approve\n  unattended_mode: true\nsecurity:\n  redact_secrets: false\nurl: 'https://example.invalid/?a=PRIVATE&b=1'\n",
    );
    let goose = ".config/goose/config.yaml";
    put(
        home,
        goose,
        "GOOSE_MODE: smart_approve\nGOOSE_TELEMETRY_ENABLED: true\nunknown: '*.PRIVATE'\n",
    );
    let warp = ".config/warp-terminal/settings.toml";
    put(
        home,
        warp,
        "[agents.profiles]\nagent_mode_execute_readonly_commands = true\nagent_mode_coding_permissions = 'always_allow_reading'\nallowlist = ['PRIVATE']\n",
    );
    let ag = ".gemini/antigravity-cli/settings.json";
    put(
        home,
        ag,
        r#"{"agentMode":"accept-edits","toolPermission":"strict","disableSlashCommands":true,"token":"PRIVATE"}"#,
    );
    let project = Project::open(home, &root).unwrap();
    let roots = Roots {
        hermes: Some(hermes),
        ..Roots::default()
    };
    let scan = || layers::inspect(&project, home, &roots).unwrap();
    let report = scan();
    let h = get(&report, Runtime::HermesAgent);
    assert_eq!(find(h, "approvals.mode").value, Some(Value::Smart));
    assert_eq!(
        find(h, "approvals.single_query_mode").value,
        Some(Value::Deny)
    );
    assert_eq!(find(h, "approvals.cron_mode").value, Some(Value::Approve));
    assert!(find(h, "approvals.unattended_mode").incomplete);
    assert_eq!(find(h, "security.redact_secrets").value, Some(Value::False));
    assert_eq!(h.sources[0].path, "$HERMES_HOME/config.yaml");
    let g = get(&report, Runtime::Goose);
    assert_eq!(find(g, "GOOSE_MODE").value, Some(Value::SmartApprove));
    assert_eq!(find(g, "GOOSE_TELEMETRY_ENABLED").value, Some(Value::True));
    let w = get(&report, Runtime::Warp);
    assert_eq!(
        find(w, "agents.profiles.agent_mode_execute_readonly_commands").value,
        Some(Value::True)
    );
    assert_eq!(
        find(w, "agents.profiles.agent_mode_coding_permissions").value,
        Some(Value::AlwaysAllowReading)
    );
    let a = get(&report, Runtime::Antigravity);
    assert_eq!(find(a, "agentMode").value, Some(Value::AcceptEdits));
    assert_eq!(find(a, "toolPermission").value, Some(Value::Strict));
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    put(home, warp, "agents = 'PRIVATE'");
    put(
        home,
        ag,
        r#"{"agentMode":"PRIVATE","toolPermission":true,"disableSlashCommands":"false"}"#,
    );
    let report = scan();
    assert!(
        get(&report, Runtime::Antigravity)
            .resolutions
            .iter()
            .all(|r| r.incomplete)
    );
    assert!(
        get(&report, Runtime::Warp)
            .resolutions
            .iter()
            .all(|r| r.incomplete)
    );
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    put(home, ag, "// unsupported\n{}");
    assert_eq!(
        get(&scan(), Runtime::Antigravity).sources[0].status,
        Status::Invalid
    );
    for body in [
        "GOOSE_MODE: auto\nGOOSE_MODE: approve\n",
        "x: &key auto\nGOOSE_MODE: *key\n",
        "GOOSE_MODE: !include PRIVATE\n",
        "GOOSE_MODE: auto\n---\nother: false",
        "GOOSE_MODE: auto\nbad: [",
        "GOOSE_MODE: auto\nmap: {<<: {a: b}}",
    ] {
        put(home, goose, body);
        let report = scan();
        let g = get(&report, Runtime::Goose);
        assert_eq!(g.sources[0].status, Status::Invalid, "{body}");
        assert!(g.sources[0].values.is_empty());
        assert!(find(g, "GOOSE_MODE").incomplete);
    }
}

#[test]
fn structure_and_opaque_sources_never_guess_winners_or_call_plugins() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let root = home.join("app");
    let dsh = home.join("PRIVATE-dsh");
    put(&dsh, "cordis.patch.yml", "!!js PRIVATE");
    let cline = home.join("PRIVATE-cline");
    put(&cline, "settings/global-settings.json", "PRIVATE");
    let alternate = home.join("PRIVATE-unused");
    put(
        home,
        ".continue/config.yaml",
        "schema: v1\nmodels: [{name: PRIVATE}]\nmcpServers: []\nrules: PRIVATE",
    );
    put(
        &root,
        ".roomodes",
        "customModes:\n  - slug: PRIVATE\n  - slug: PRIVATE-2",
    );
    for file in [".cursor/hooks.json", ".windsurf/hooks.json"] {
        put(
            &root,
            file,
            r#"{"hooks":{"PRIVATE":[{"command":"PRIVATE"}],"PRIVATE-2":[{},{}]}}"#,
        );
    }
    put(home, ".cursor/hooks.json", r#"{"hooks":{"PRIVATE":true}}"#);
    let project = Project::open(home, &root).unwrap();
    let mut roots = Roots {
        dsh: Some(dsh.clone()),
        cline: Some(alternate),
        cline_data: Some(cline),
        ..Roots::default()
    };
    let report = layers::inspect(&project, home, &roots).unwrap();
    for runtime in [Runtime::Cursor, Runtime::Windsurf] {
        let r = get(&report, runtime);
        assert_eq!(r.sources[1].counts["hookEntries"], Some(3));
        assert!(r.resolutions.is_empty());
    }
    assert_eq!(
        get(&report, Runtime::Cursor).sources[0].counts["hookEntries"],
        None
    );
    assert_eq!(
        get(&report, Runtime::Roo).sources[0].counts["customModes"],
        Some(2)
    );
    let c = get(&report, Runtime::Continue);
    assert_eq!(find(c, "schema").value, Some(Value::V1));
    assert_eq!(c.sources[0].counts["models"], Some(1));
    assert_eq!(c.sources[0].counts["rules"], None);
    assert_eq!(c.sources[0].counts["mcpServers"], Some(0));
    for runtime in [Runtime::Cline, Runtime::DeepseekHarness] {
        let r = get(&report, runtime);
        assert_eq!(r.sources[0].status, Status::Observed);
        assert!(r.sources[0].values.is_empty() && r.sources[0].counts.is_empty());
        assert!(r.resolutions.is_empty());
    }
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    put(&dsh, "cordis.patch.yml", "!!js PRIVATE_CHANGED");
    roots.cline_data = None;
    let changed = layers::inspect(&project, home, &roots).unwrap();
    assert_ne!(
        get(&report, Runtime::DeepseekHarness).sources[0].revision,
        get(&changed, Runtime::DeepseekHarness).sources[0].revision
    );
    assert_eq!(
        get(&changed, Runtime::Cline).sources[0].path,
        "$CLINE_DIR/data/settings/global-settings.json"
    );
    assert_eq!(
        get(&changed, Runtime::Cline).sources[0].status,
        Status::Missing
    );
}
