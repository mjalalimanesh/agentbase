use agentbase_backend::{
    Evidence::{Observed, Unknown},
    inventory::{Reason, scan},
    local::{LocalError, Project},
    registry::Runtime::*,
};
use std::{fs, path::Path};

fn put(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

#[test]
fn shared_configuration_does_not_establish_installation_or_a_session() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("sample");
    fs::create_dir(&dir).unwrap();
    let project = Project::open(root.path(), &dir).unwrap();
    let empty = scan(&project).unwrap();
    assert!(empty.skills.is_empty() && empty.gaps.is_empty());
    let file = dir.join(".agents/skills/only/SKILL.md");
    put(&file, "---\ndescription: private fixture\n---\nBody");
    let inventory = scan(&project).unwrap();
    assert_eq!(inventory.skills.len(), 1);
    assert_eq!(inventory.skills[0].resource.consumers.len(), 12);
    assert_eq!(inventory.presence[&Codex].shared_resource, Observed);
    for state in inventory.presence.values() {
        assert_eq!(state.configuration, Unknown);
        assert_eq!(state.installation, Unknown);
        assert_eq!(state.active_session, Unknown);
    }
    let wire = serde_json::to_string(&inventory).unwrap();
    assert!(!wire.contains("private fixture") && !wire.contains("Body"));
    assert!(!wire.contains(root.path().to_str().unwrap()));
    put(&file, "changed");
    let changed = scan(&project).unwrap();
    assert_eq!(
        inventory.skills[0].resource.id,
        changed.skills[0].resource.id
    );
    assert_ne!(
        inventory.skills[0].resource.revision,
        changed.skills[0].resource.revision
    );
}

#[test]
fn invalid_and_oversized_files_have_gaps_without_leaking_input() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    let skills = dir.join(".pi/skills");
    for (name, text) in [
        ("broken", "---\nbroken: [\n---"),
        ("unclosed", "---\nname: incomplete"),
        ("code", "---js\n({})\n---"),
        ("supported", "---json\n{}\n---"),
        ("unicode", "\u{feff}---\r\nname: 雨\r\n---\r\n"),
    ] {
        put(&skills.join(name).join("SKILL.md"), text);
    }
    put(&skills.join("large/SKILL.md"), &"x".repeat(1024 * 1024 + 1));
    let project = Project::open(root.path(), &dir).unwrap();
    let inventory = scan(&project).unwrap();
    assert_eq!(inventory.skills.len(), 2);
    assert_eq!(inventory.gaps.len(), 4);
    assert!(
        inventory
            .gaps
            .iter()
            .any(|gap| gap.reason == Reason::SizeLimit)
    );
    assert_eq!(inventory.presence[&Pi].configuration, Observed);
    assert_eq!(inventory.presence[&Pi].active_session, Unknown);
    assert!(!inventory.truncated);
    assert!(matches!(
        Project::open(root.path(), &skills),
        Err(LocalError::Untrusted)
    ));
    assert!(matches!(
        Project::open(root.path(), &root.path().join("absent")),
        Err(LocalError::Missing)
    ));
}

#[cfg(unix)]
#[test]
fn aliased_bundles_are_unique_while_links_outside_the_scope_are_excluded() {
    use std::os::unix::fs::symlink;
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path().join("project");
    let native = dir.join(".pi/skills/original");
    let shared = dir.join(".agents/skills");
    put(&native.join("SKILL.md"), "test");
    put(&dir.join("outside/SKILL.md"), "outside");
    fs::create_dir_all(shared.join("unsafe")).unwrap();
    symlink(&native, shared.join("alias")).unwrap();
    symlink(dir.join("outside"), shared.join("escape")).unwrap();
    symlink(dir.join("outside/SKILL.md"), shared.join("unsafe/SKILL.md")).unwrap();
    symlink(&shared, shared.join("cycle")).unwrap();
    symlink(dir.join("missing"), shared.join("dangling")).unwrap();
    let project = Project::open(parent.path(), &dir).unwrap();
    let inventory = scan(&project).unwrap();
    assert_eq!(inventory.skills.len(), 1);
    let skill = &inventory.skills[0].resource;
    assert_eq!(skill.source, ".pi/skills/original/SKILL.md");
    assert_eq!(skill.consumers.len(), 12);
    assert_eq!(
        skill
            .consumers
            .iter()
            .find(|c| c.runtime == Pi)
            .unwrap()
            .path,
        ".pi/skills/original"
    );
    for reason in [
        Reason::Cycle,
        Reason::BrokenLink,
        Reason::OutsideScope,
        Reason::InvalidPath,
    ] {
        assert!(inventory.gaps.iter().any(|g| g.reason == reason));
    }
    let link = parent.path().join("link");
    symlink(&dir, &link).unwrap();
    assert!(matches!(
        Project::open(parent.path(), &link),
        Err(LocalError::Untrusted)
    ));
}
