#![cfg(target_os = "linux")]
use agentbase_backend::{
    local::Project,
    profiles::{self, Error, manifest::Manifest},
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use tempfile::tempdir;

fn entry(slot: &str, spec: Value) -> Value {
    json!({"slot":slot,"spec":spec,"requires":[]})
}
fn make(entries: Vec<Value>) -> Value {
    json!({"schema":1,"name":"Project basics","origin":null,"items":entries})
}

fn hooks(enabled: bool) -> Value {
    json!({"kind":"hooks","enabled":enabled})
}
fn reference(family: &str) -> Value {
    json!({"kind":"resource","revision":"a".repeat(64),"family":family,"agents":["codex","claude-code"]})
}

#[test]
fn deterministic_git_document_without_local_bindings_or_arbitrary_content() {
    let mut switch = entry("switch", hooks(false));
    switch["requires"] = json!(["audit", "rules"]);
    let mut items = vec![
        switch,
        entry("rules", reference("instruction")),
        entry("audit", reference("skill")),
        entry("plugin", reference("plugin")),
        entry("check", reference("hook")),
        entry("tool", reference("mcp")),
        entry(
            "tips",
            json!({"kind":"claude","layer":"local","key":"spinnerTipsEnabled","desired":"off"}),
        ),
        entry(
            "search",
            json!({"kind":"codex","key":"web_search","value":"cached"}),
        ),
    ];
    let first = Manifest::parse(&make(items.clone()).to_string()).unwrap();
    items[0]["requires"] = json!(["rules", "audit"]);
    items[2]["spec"]["agents"] = json!(["claude-code", "codex"]);
    items.reverse();
    let second = Manifest::parse(&make(items).to_string()).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.revision().unwrap(), second.revision().unwrap());
    let doc = first.document().unwrap();
    assert!(doc.ends_with('\n'));
    assert_eq!(Manifest::parse(&doc).unwrap().document().unwrap(), doc);
    let project = tempdir().unwrap();
    let mut m = make(vec![]);
    for field in [
        "token",
        "path",
        "history",
        "events",
        "session",
        "commands",
        "bindings",
        "environment",
        "unknown",
    ] {
        m[field] = json!("PRIVATE");
        assert!(matches!(
            Manifest::parse(&m.to_string()),
            Err(Error::Format)
        ));
        m.as_object_mut().unwrap().remove(field);
    }
    for value in [
        "../tmp",
        "SECRET-123",
        "sk-1234567890abcdefghijkl",
        "bearer PRIVATE",
        "token-value",
        "a=b",
        "a\nb",
        "a://b",
        "PRIVATE/path",
    ] {
        m["name"] = json!(value);
        assert!(matches!(Manifest::parse(&m.to_string()), Err(Error::Name)));
    }
    m["name"] = json!(project.path());
    assert!(Manifest::parse(&m.to_string()).is_err());
    let mut m = make(vec![entry("sample", reference("hook"))]);
    m["items"][0]["spec"]["command"] = json!("sh script.sh");
    assert!(Manifest::parse(&m.to_string()).is_err());
    m["schema"] = json!(3);
    assert!(Manifest::parse(&m.to_string()).is_err());
    assert!(matches!(
        Manifest::parse(&doc.replace("\"schema\": 1", "\"schema\": 2")),
        Err(Error::Version)
    ));
    assert!(Manifest::parse(&doc.replace("\"schema\": 1", "\"schema\": 1,\"schema\": 1")).is_err());
    assert!(matches!(
        Manifest::parse(&" ".repeat(65537)),
        Err(Error::Size)
    ));
}

#[test]
fn reject_incompatible_values_overlapping_switches_and_dependency_cycles() {
    let bad = [
        json!({"kind":"claude","layer":"user","key":"showTurnDuration","desired":"off"}),
        json!({"kind":"codex","key":"sandbox_mode","value":"danger-full-access"}),
        json!({"kind":"codex","key":"approval_policy","value":"live"}),
    ];
    for value in bad {
        let text = make(vec![entry("bad", value)]).to_string();
        assert!(matches!(Manifest::parse(&text), Err(Error::Unsupported)));
    }
    let native = json!({"kind":"codex","key":"features.hooks","value":"enabled"});
    let m = make(vec![entry("a", native), entry("b", hooks(false))]);
    assert!(matches!(
        Manifest::parse(&m.to_string()),
        Err(Error::Duplicate)
    ));
    let mut m = make(vec![entry("a", hooks(false)), entry("b", reference("mcp"))]);
    m["items"][0]["requires"] = json!(["missing"]);
    assert!(matches!(
        Manifest::parse(&m.to_string()),
        Err(Error::Dependency)
    ));
    m["items"][0]["requires"] = json!(["b"]);
    m["items"][1]["requires"] = json!(["a"]);
    assert!(matches!(
        Manifest::parse(&m.to_string()),
        Err(Error::Dependency)
    ));
    m["items"][1]["requires"] = json!(["a", "a"]);
    assert!(matches!(
        Manifest::parse(&m.to_string()),
        Err(Error::Dependency)
    ));
}

fn project(root: &Path, name: &str) -> Project {
    let path = root.join(name);
    fs::create_dir_all(&path).unwrap();
    Project::open(root, &path).unwrap()
}
fn query(home: &Path, project: &Project, q: Value) -> Result<Value, Error> {
    profiles::query(home, project, serde_json::from_value(q).unwrap())
}
fn write(home: &Path, project: &Project, w: Value) -> Result<Value, Error> {
    profiles::write(home, project, serde_json::from_value(w).unwrap())
}
fn review(home: &Path, p: &Project, m: &Value, prior: &Value) -> Result<(Value, Value), Error> {
    let draft = json!({"base":prior,"document":m.to_string()});
    let response = query(home, p, json!({"action":"review","draft":draft}))?;
    let save = json!({"action":"save","draft":draft,"token":response["token"]});
    Ok((response, save))
}

#[test]
fn named_empty_profile_versions_and_concurrent_draft_reviews() {
    let root = tempdir().unwrap();
    let home = root.path();
    let p = project(home, "a");
    let other = project(home, "b");
    let m = make(vec![]);
    let (result, save) = review(home, &p, &m, &Value::Null).unwrap();
    assert_eq!(result["differences"], json!([]));
    assert!(!home.join(".skillhub").exists());
    assert!(matches!(
        write(home, &other, save.clone()),
        Err(Error::Conflict)
    ));
    let saved = write(home, &p, save).unwrap();
    let database = home.join(".skillhub/agentbase/profiles.sqlite3");
    assert_eq!(
        fs::metadata(database).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let base = &saved["version"];
    let mut next = make(vec![entry("guard", hooks(false))]);
    next["name"] = json!("Renamed");
    let (_, save1) = review(home, &p, &next, base).unwrap();
    next["name"] = json!("Different");
    let (_, save2) = review(home, &p, &next, base).unwrap();
    let changed = write(home, &p, save1).unwrap();
    assert_eq!(changed["number"], 2);
    assert!(matches!(write(home, &p, save2), Err(Error::Conflict)));
    let detail = query(
        home,
        &other,
        json!({"action":"show","version":changed["version"],"compare":base["revision"]}),
    )
    .unwrap();
    assert_eq!(detail["comparison"].as_array().unwrap().len(), 1);
    assert_eq!(detail["comparison"][0]["before"], Value::Null);
    assert_eq!(detail["history"].as_array().unwrap().len(), 2);
    assert_eq!(detail["manifest"]["name"], "Renamed");
    assert_eq!(detail["compared"]["name"], "Project basics");
    assert!(matches!(
        write(home, &p, json!({"action":"delete","version":base})),
        Err(Error::Conflict)
    ));
    write(
        home,
        &p,
        json!({"action":"delete","version":changed["version"]}),
    )
    .unwrap();
    assert!(matches!(
        query(home, &p, json!({"action":"show","version":base})),
        Err(Error::Missing)
    ));
}

#[test]
fn collection_releases_must_extend_the_reviewed_origin_and_surface_dependency_changes() {
    let root = tempdir().unwrap();
    let home = root.path();
    let p = project(home, "a");
    for kind in ["team", "community"] {
        let mut m = make(vec![
            entry("skill", reference("skill")),
            entry("tool", reference("mcp")),
        ]);
        m["items"][0]["requires"] = json!(["tool"]);
        m["origin"] = json!({"kind":kind,"collection":"Tooling","release":1,"previous":null});
        let (_, save) = review(home, &p, &m, &Value::Null).unwrap();
        let first = write(home, &p, save).unwrap();
        let base = &first["version"];
        m["origin"]["release"] = json!(2);
        m["items"][1]["spec"]["revision"] = json!("2".repeat(64));
        m["origin"]["previous"] = json!("0".repeat(64));
        assert!(matches!(review(home, &p, &m, base), Err(Error::Origin)));
        m["origin"]["previous"] = base["revision"].clone();
        m["origin"]["collection"] = json!("Unrelated");
        assert!(matches!(review(home, &p, &m, base), Err(Error::Origin)));
        m["origin"]["collection"] = json!("Tooling");
        let (plan, save) = review(home, &p, &m, base).unwrap();
        assert_eq!(plan["differences"][0]["slot"], "tool");
        assert_eq!(
            plan["differences"][0]["before"]["spec"]["revision"],
            "a".repeat(64)
        );
        assert_eq!(
            plan["differences"][0]["after"]["spec"]["revision"],
            "2".repeat(64)
        );
        let current = query(home, &p, json!({"action":"show","version":base})).unwrap();
        assert_eq!(current["manifest"]["origin"]["release"], 1);
        assert_eq!(write(home, &p, save).unwrap()["number"], 2);
    }
}
