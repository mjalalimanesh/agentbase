use super::*;
use documents::{Family, Selection};
use serde_json::json;
use std::fs;

fn put(root: &Path, name: &str, content: &str) {
    let file = root.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

#[test]
fn layers_and_memory_are_evidence_only() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let root = home.join("example");
    for name in [
        "AGENTS.md",
        "AGENTS.override.md",
        "CLAUDE.md",
        "CLAUDE.local.md",
        ".cursor/rules/fixture.mdc",
        "memory-bank/fixture.md",
    ] {
        put(&root, name, "PRIVATE");
    }
    put(home, "custom/AGENTS.md", "PRIVATE");
    put(home, "custom/AGENTS.override.md", "  \n");
    put(home, "custom/memories/MEMORY.md", "PRIVATE");
    let mut project = Project::open(home, &root).unwrap();
    project.codex_home = Some(home.join("custom"));
    let r = inspect(&project, home, BTreeMap::new()).unwrap();
    let doc = |path: &str| r.documents.iter().find(|d| d.path == path).unwrap();
    assert_eq!(doc("AGENTS.override.md").selection, Selection::Preferred);
    assert_eq!(doc("AGENTS.md").selection, Selection::Shadowed);
    assert_eq!(doc("$CODEX_HOME/AGENTS.md").selection, Selection::Preferred);
    assert_eq!(doc("CLAUDE.local.md").layer, Layer::Local);
    assert_eq!(doc(".cursor/rules/fixture.mdc").family, Family::Rule);
    for name in ["$CODEX_HOME/memories/MEMORY.md", "memory-bank/fixture.md"] {
        assert_eq!(doc(name).bytes, Some(7));
        assert_eq!(doc(name).revision, None);
    }
    assert!(!serde_json::to_string(&r).unwrap().contains("PRIVATE"));
    assert!(!home.join(".skillhub").exists());
    fs::write(root.join("AGENTS.override.md"), [255]).unwrap();
    let report = inspect(&project, home, BTreeMap::new()).unwrap();
    assert_eq!(
        report
            .documents
            .iter()
            .find(|d| d.path == "AGENTS.md")
            .unwrap()
            .selection,
        Selection::Unknown
    );
}

#[test]
fn locks_are_versioned_and_manifests_are_redacted() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let root = home.join("example");
    let skill = root.join(".agents/skills/demo");
    put(&skill, "SKILL.md", "# hi\n");
    let lock = |version| {
        put(&root,"skills-lock.json",&json!({
        "version":version,"skills":{"demo":{"source":"owner/repo","sourceType":"github","commit":"a".repeat(40),
        "computedHash":"93c36952d8843b33e68ae970ebabcc03e1687c9bb0dd1ecaf357060318952f55"}}}).to_string())
    };
    lock(2);
    let project = Project::open(home, &root).unwrap();
    let scan = || inspect(&project, home, BTreeMap::new()).unwrap();
    let r = scan();
    let s = &r.bundles[0];
    assert_eq!(s.origin, Origin::Git);
    assert_eq!(s.repository.as_deref(), Some("owner/repo"));
    assert_eq!(s.lock_integrity, Integrity::Matched);
    assert_eq!(s.integrity, Integrity::Missing);
    lock(1);
    assert_eq!(scan().bundles[0].lock_integrity, Integrity::Unverified);
    lock(2);
    put(
        &skill,
        "agents/openai.yaml",
        "dependencies:\n  tools:\n  - {type: mcp, value: PRIVATE}\n  - {type: mcp, value: missing}\n",
    );
    put(
        &root,
        ".codex/config.toml",
        "[mcp_servers.PRIVATE]\ncommand = \"fixture\"\n",
    );
    put(
        &root,
        "plugins/example/.claude-plugin/plugin.json",
        r#"{"dependencies":["other"],"repository":"https://user:PRIVATE@github.com/org/data.git"}"#,
    );
    put(
        &root,
        "plugins/example/package.json",
        r#"{"version":"1.0.0","dependencies":{"a":"^3.2.1","b":"2.0.0","c":"https://PRIVATE"}} "#,
    );
    put(&root, "plugins/inert/package.json", "{}");
    let r = scan();
    assert_eq!(r.bundles.len(), 2);
    let s = &r.bundles[0];
    assert_eq!(s.lock_integrity, Integrity::Mismatch);
    assert_eq!(s.dependencies.len(), 2);
    assert_eq!(s.dependencies[0].declared, Some(true));
    assert_eq!(s.dependencies[1].declared, Some(false));
    let plugin = &r.bundles[1];
    assert_eq!(plugin.repository, None);
    assert_eq!(plugin.dependencies.len(), 4);
    assert_eq!(plugin.dependencies[2].revision.as_deref(), Some("2.0.0"));
    assert_eq!(plugin.dependencies[1].revision, None);
    assert!(!serde_json::to_string(&r).unwrap().contains("PRIVATE"));
    put(
        &root,
        "skills-lock.json",
        r#"{"version":2,"skills":{},"skills":{}}"#,
    );
    assert_eq!(scan().lock_status, Status::Invalid);
    assert_eq!(scan().bundles[0].origin, Origin::Missing);
}

#[cfg(unix)]
#[test]
fn reviewed_pins_use_current_bytes_and_compare_and_swap() {
    use crate::storage::{Store, StoreError};
    use pins::Change;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let root = home.join("example");
    let skill = root.join(".agents/skills/demo");
    put(&skill, "SKILL.md", "fixture");
    let project = Project::open(home, &root).unwrap();
    let mut store = Store::open(home, &project.workspace).unwrap();
    let scan = |s: &Store| inspect(&project, home, s.pins().unwrap()).unwrap();
    let initial = scan(&store);
    let first = &initial.bundles[0];
    let add = Change {
        reference: first.id.clone(),
        previous: None,
        approved: first.digest.clone(),
    };
    store.update_pin(&add, &initial).unwrap();
    assert!(matches!(
        store.update_pin(&add, &initial),
        Err(StoreError::Conflict)
    ));
    assert_eq!(scan(&store).bundles[0].integrity, Integrity::Matched);
    put(&skill, "scripts/inert.sh", "fixture");
    let r = scan(&store);
    assert_eq!(r.bundles[0].integrity, Integrity::Mismatch);
    let mut replace = Change {
        reference: first.id.clone(),
        previous: r.bundles[0].pin.clone(),
        approved: r.bundles[0].digest.clone(),
    };
    put(&skill, "metadata.json", "{}");
    assert!(matches!(
        store.update_pin(&replace, &scan(&store)),
        Err(StoreError::Conflict)
    ));
    let current = scan(&store);
    replace.approved = current.bundles[0].digest.clone();
    store.update_pin(&replace, &current).unwrap();
    let link = skill.join("linked");
    std::os::unix::fs::symlink(home.join("other"), &link).unwrap();
    let unsafe_link = scan(&store);
    assert_eq!(unsafe_link.bundles[0].integrity, Integrity::Unverified);
    assert_eq!(unsafe_link.bundles[0].digest, None);
    fs::remove_file(link).unwrap();
    fs::File::create(skill.join("large"))
        .unwrap()
        .set_len(9 * 1024 * 1024)
        .unwrap();
    assert_eq!(scan(&store).bundles[0].integrity, Integrity::Unverified);
    fs::rename(&skill, root.join("moved")).unwrap();
    let absent = scan(&store);
    assert_eq!(absent.orphan_pins.len(), 1);
    let mut remove = Change {
        reference: first.id.clone(),
        previous: replace.previous,
        approved: None,
    };
    assert!(matches!(
        store.update_pin(&remove, &absent),
        Err(StoreError::Conflict)
    ));
    remove.previous = absent.orphan_pins.get(&first.id).cloned();
    store.update_pin(&remove, &absent).unwrap();
    assert!(store.pins().unwrap().is_empty());
}
