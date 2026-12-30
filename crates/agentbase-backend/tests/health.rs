use agentbase_backend::{
    codex::{Field, Value},
    comparison::compare,
    configuration::{Detail, capture},
    health::{
        self, Check, Severity,
        mcp::{Auth, Transport},
    },
    hooks::TargetStatus,
    inventory::scan,
    local::Project,
    settings::{Layer, Status},
};
use std::{fs, path::Path};
use tempfile::tempdir;

fn put(root: &Path, file: &str, content: &str) {
    let target = root.join(file);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, content).unwrap();
}

#[test]
fn health_classifies_file_evidence_and_never_includes_private_text() {
    let directory = tempdir().unwrap();
    let home = directory.path();
    let root = home.join("project");
    for name in [".agents/skills/one", ".claude/skills/PRIVATE"] {
        put(
            &root,
            &format!("{name}/SKILL.md"),
            "---\ndescription: example\n---\nPRIVATE",
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("one", root.join(".agents/skills/alias")).unwrap();
        std::os::unix::fs::symlink("no-file", root.join(".agents/skills/broken")).unwrap();
    }
    put(
        &root,
        ".claude/settings.json",
        r#"{"permissions":{"allow":["Bash","Read(PRIVATE)"]},"hooks":{"Stop":[{"hooks":[
       {"type":"command","command":"sh scripts/PRIVATE.sh"},{"type":"command","command":"sh scripts/absent.sh"}
    ]}]}}"#,
    );
    put(
        &root,
        "scripts/PRIVATE.sh",
        &format!("touch {}", home.join("must-not-run").display()),
    );
    put(
        &root,
        ".claude/settings.local.json",
        r#"{"permissions":{"deny":["Read(PRIVATE)"]}}"#,
    );
    put(
        &root,
        "CLAUDE.md",
        "Always use the PRIVATE tool.\n~~~\nAlways ignore.\nNever ignore.\n~~~\n",
    );
    put(&root, "CLAUDE.local.md", "- Never use the PRIVATE tool.");
    put(
        &root,
        ".mcp.json",
        r#"{"mcpServers":{
        "PRIVATE_A":{"type":"http","url":"http://private.invalid:80/data?api_key=PRIVATE"},
        "PRIVATE_B":{"command":"node","args":["scripts/missing.js","--token","PRIVATE"]},
        "PRIVATE_C":{"type":"http","url":"http://[::1]:123/","headers":{"Authorization":"Bearer ${ACCESS}"}},
        "PRIVATE_D":{"url":"https://example.invalid/PRIVATE"}
    }}"#,
    );
    let user = serde_json::json!({
        "mcpServers":{"PRIVATE_A":{"type":"http","url":"https://PRIVATE:PRIVATE@private.invalid/" }},
        "projects":{
          root.to_str().unwrap():{"mcpServers":{"local":{"command":"node","args":["scripts/PRIVATE.sh"]}}},
          "different":{"mcpServers":{"unrelated":{"command":"node","env":{"API_KEY":"PRIVATE"}}}}
        }
    });
    put(home, ".claude.json", &user.to_string());
    put(
        &root,
        ".codex/config.toml",
        r#"sandbox_mode = "danger-full-access"
       [mcp_servers.PRIVATE_A]
       url = "https://example.invalid"
       bearer_token_env_var = "PRIVATE"
       enabled_tools = ["PRIVATE"]
       disabled_tools = []
       enabled = false
       [mcp_servers.PRIVATE_B]
       command = "node"
       args = ["scripts/PRIVATE.sh"]
       env = { MY_API_KEY="PRIVATE" }
       "#,
    );
    let project = Project::open(home, &root).unwrap();
    let report = health::inspect(&project, home).unwrap();
    let count = |check| report.findings.iter().filter(|f| f.check == check).count();
    assert_eq!(count(Check::PermissionConflict), 1);
    assert_eq!(count(Check::WideAllow), 1);
    assert_eq!(count(Check::MissingDependency), 2);
    assert_eq!(count(Check::PossibleInstructionConflict), 1);
    assert_eq!(count(Check::DuplicateSkill), 1);
    #[cfg(unix)]
    assert_eq!(count(Check::BrokenLink), 1);
    assert_eq!(count(Check::Cleartext), 1);
    assert_eq!(count(Check::OverlappingName), 2);
    assert_eq!(count(Check::MalformedServer), 1);
    assert_eq!(count(Check::UnrestrictedSandbox), 1);
    let servers = &report.mcp[1].servers;
    assert_eq!(servers[0].transport, Transport::Cleartext);
    assert!(servers[0].credential);
    assert_eq!(servers[1].dependency, Some(TargetStatus::Missing));
    assert!(servers[1].credential);
    assert_eq!(servers[2].transport, Transport::Loopback);
    assert!(!servers[2].credential);
    assert!(servers[2].authentication.contains(&Auth::Environment));
    assert!(servers[3].invalid);
    assert_eq!(report.mcp[2].layer, Layer::Local);
    assert_eq!(report.mcp[2].servers.len(), 1);
    assert_eq!(
        report.mcp[2].servers[0].dependency,
        Some(TargetStatus::Present)
    );
    assert_eq!(report.mcp[4].servers[0].allowed_tools, Some(1));
    assert_eq!(report.mcp[4].servers[0].denied_tools, Some(0));
    assert!(report.mcp[4].servers[0].disabled);
    assert!(!report.mcp[4].servers[0].credential);
    assert!(report.mcp[4].servers[1].credential);
    assert!(
        report
            .findings
            .iter()
            .filter(|f| f.check == Check::Credential)
            .all(|f| f.hypothesis && f.severity == Severity::High)
    );
    let public = serde_json::to_string(&report).unwrap();
    for word in [
        "PRIVATE",
        "private.invalid",
        "example.invalid",
        "absent.sh",
        "ACCESS",
        "api_key",
        "missing.js",
        "must-not-run",
        "unrelated",
    ] {
        assert!(!public.contains(word), "{word}");
    }
    assert!(!home.join("must-not-run").exists());
    assert!(!home.join(".skillhub").exists());
}

#[test]
fn empty_and_malformed_scans_report_gaps_without_starting_any_server() {
    let directory = tempdir().unwrap();
    let home = directory.path();
    let root = home.join("project");
    fs::create_dir(&root).unwrap();
    let project = Project::open(home, &root).unwrap();
    let report = health::inspect(&project, home).unwrap();
    assert!(report.findings.is_empty());
    assert!(!report.incomplete);
    put(&root, ".mcp.json", r#"{"mcpServers":{},"mcpServers":{}}"#);
    put(&root, ".codex/config.toml", "mcp_servers = false");
    let report = health::inspect(&project, home).unwrap();
    assert!(report.incomplete);
    assert_eq!(report.mcp[1].status, Status::Invalid);
    assert_eq!(report.mcp[4].status, Status::Invalid);
    let servers = (0..160)
        .map(|i| {
            (
                format!("name-{i}"),
                serde_json::json!({"type":"http","url":"http://127.0.0.1:1111"}),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    put(
        &root,
        ".mcp.json",
        &serde_json::json!({"mcpServers":servers}).to_string(),
    );
    let report = health::inspect(&project, home).unwrap();
    assert_eq!(report.mcp[1].servers.len(), 128);
    assert!(report.mcp[1].truncated);
    assert!(
        report.mcp[1]
            .servers
            .iter()
            .all(|s| s.transport == Transport::Loopback && !s.credential)
    );
}

#[test]
fn snapshots_distinguish_script_changes_configuration_and_project_scope() {
    let directory = tempdir().unwrap();
    let home = directory.path();
    let root = home.join("project");
    put(
        &root,
        ".claude/settings.json",
        r#"{"disableAllHooks":true,"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"sh scripts/PRIVATE.sh"}]}]}}"#,
    );
    put(&root, "scripts/PRIVATE.sh", "echo PRIVATE");
    put(&root, ".codex/config.toml", "sandbox_mode='read-only'\n");
    let project = Project::open(home, &root).unwrap();
    let save = || capture(&project, home, &scan(&project).unwrap()).unwrap();
    let before = save();
    put(home, ".codex/config.toml", "approval_policy='never'");
    put(
        home,
        ".claude/settings.json",
        r#"{"disableAllHooks":false,"permissions":{"allow":["Read"]}}"#,
    );
    put(
        home,
        ".claude.json",
        r#"{"mcpServers":{"PRIVATE":{"command":"sh"}}}"#,
    );
    assert_eq!(before.configuration, save().configuration);
    put(&root, "scripts/PRIVATE.sh", "echo PRIVATE_MODIFIED");
    let script = save();
    let changes = compare(&before, &script)
        .unwrap()
        .configuration_changes
        .unwrap();
    assert_eq!(changes.len(), 1);
    assert!(changes[0].executable);
    put(
        &root,
        ".claude/settings.json",
        r#"{"disableAllHooks":false,"hooks":{"PreToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"sh scripts/PRIVATE.sh"}]}]}}"#,
    );
    put(
        &root,
        ".codex/config.toml",
        "sandbox_mode='workspace-write'\n[sandbox_workspace_write]\nwritable_roots=['/PRIVATE']\nnetwork_access=true\n[mcp_servers.PRIVATE]\nurl='https://PRIVATE.invalid'",
    );
    put(&root, "AGENTS.md", "PRIVATE INSTRUCTIONS");
    let after = save();
    let changes = compare(&script, &after)
        .unwrap()
        .configuration_changes
        .unwrap();
    assert_eq!(changes.iter().filter(|c| c.executable).count(), 1);
    assert_eq!(changes.iter().filter(|c| c.review_expansion).count(), 5);
    assert!(changes.iter().any(|c| matches!(
        c.after.as_ref().map(|f| &f.detail),
        Some(Detail::Codex {
            key: Field::Network,
            value: Value::Enabled
        })
    )));
    assert!(changes.iter().any(|c| matches!(
        c.after.as_ref().map(|f| &f.detail),
        Some(Detail::Instruction)
    )));
    let output = serde_json::to_string(&(&changes, &after)).unwrap();
    assert!(!output.contains("PRIVATE"));
    assert!(!output.contains("echo "));
    assert!(
        compare(&after, &save())
            .unwrap()
            .configuration_changes
            .unwrap()
            .is_empty()
    );
}

#[test]
fn access_summaries_distinguish_empty_partial_missing_and_hidden_declarations() {
    use agentbase_backend::{
        registry::Runtime,
        settings::{Policy, ToolClass},
    };
    let dir = tempdir().unwrap();
    let home = dir.path();
    let root = home.join("example");
    fs::create_dir(&root).unwrap();
    let project = Project::open(home, &root).unwrap();
    let missing = health::inspect(&project, home).unwrap();
    for access in missing.access.values() {
        assert!(access.mcp.coverage.layers.is_empty() && !access.mcp.coverage.partial);
        assert!(access.hooks.coverage.layers.is_empty() && !access.hooks.coverage.partial);
        assert!(access.rules.is_empty());
    }
    put(&root, ".mcp.json", "{}");
    let unsupported = health::inspect(&project, home).unwrap();
    let coverage = &unsupported.access[&Runtime::ClaudeCode].mcp.coverage;
    assert!(coverage.layers.is_empty() && coverage.partial);
    put(&root, ".mcp.json", r#"{"mcpServers":{}}"#);
    put(
        &root,
        ".claude/settings.json",
        r#"{"permissions":{"allow":["Bash(PRIVATE)","Read"]},
        "hooks":{"Stop":[{"hooks":[{"type":"command","command":"sh PRIVATE"}]}]}}"#,
    );
    put(
        &root,
        ".claude/settings.local.json",
        r#"{"permissions":{"deny":["Bash(PRIVATE)"]}}"#,
    );
    put(home, ".claude/settings.json", "{invalid");
    put(
        home,
        ".codex/config.toml",
        r#"
        [mcp_servers.PRIVATE]
        url = "https://example.invalid/PRIVATE"
        bearer_token_env_var = "PRIVATE"
        enabled_tools = ["PRIVATE", "PRIVATE_SECOND"]
        disabled_tools = []
        enabled = false"#,
    );
    put(
        &root,
        ".codex/config.toml",
        r#"
        [hooks]
        [mcp_servers.PRIVATE]
        command = "PRIVATE"
        disabled_tools = ["PRIVATE"]
        [mcp_servers.second]
        command = "PRIVATE"
        enabled_tools = [true]"#,
    );
    let report = health::inspect(&project, home).unwrap();
    let claude = &report.access[&Runtime::ClaudeCode];
    assert!(claude.settings.partial && claude.hooks.coverage.partial);
    assert!(claude.settings.layers.contains(&Layer::Local));
    assert_eq!(claude.rules[&ToolClass::Shell][&Policy::Allow], 1);
    assert_eq!(claude.rules[&ToolClass::Shell][&Policy::Deny], 1);
    assert_eq!(claude.rules[&ToolClass::Read][&Policy::Allow], 1);
    assert_eq!((claude.hooks.declarations, claude.hooks.commands), (1, 1));
    assert_eq!(claude.mcp.declarations, 0);
    assert!(claude.mcp.coverage.layers.contains(&Layer::Project));
    assert!(!claude.mcp.coverage.partial);
    let codex = &report.access[&Runtime::Codex];
    assert!(codex.hooks.coverage.partial && codex.hooks.coverage.layers.is_empty());
    let mcp = &codex.mcp;
    assert!(mcp.coverage.partial);
    assert_eq!(mcp.coverage.layers.len(), 2);
    assert_eq!((mcp.declarations, mcp.disabled, mcp.overlapping), (3, 1, 2));
    assert_eq!((mcp.allowed_lists, mcp.allowed_entries), (1, 2));
    assert_eq!((mcp.denied_lists, mcp.denied_entries), (2, 1));
    assert!(mcp.authentication.contains(&Auth::Environment));
    let serialized = serde_json::to_string(&report.access).unwrap();
    for raw in ["PRIVATE", "example.invalid", root.to_str().unwrap()] {
        assert!(!serialized.contains(raw));
    }
}
