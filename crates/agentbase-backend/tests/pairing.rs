#![cfg(unix)]

use agentbase_backend::{
    activity::{Adapter, Command, Kind},
    inbox::Rule,
    investigation::Selection,
    local::Project,
    registry::Runtime,
    storage::Store,
};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn inbox_and_investigation_resolve_the_same_call_only_when_unambiguous() {
    for case in [
        "plain",
        "interleaved",
        "duplicate",
        "missing",
        "gap",
        "turn",
        "grant",
        "mismatch",
    ] {
        let home = tempdir().unwrap();
        let root = home.path().join("fixture");
        std::fs::create_dir(&root).unwrap();
        let project = Project::open(home.path(), &root).unwrap();
        let mut store = Store::open(home.path(), &project.workspace).unwrap();
        let mut consent = store.set_activity_consent(true).unwrap();
        let mut adapter = Adapter::new(Runtime::Codex, project.workspace.clone()).unwrap();
        let mut push = |value, at| {
            adapter
                .ingest(&serde_json::to_vec(&value).unwrap(), at)
                .unwrap()
                .remove(0)
        };
        let start = push(json!({"type":"thread.started","thread_id":"session"}), 1);
        let command = json!({"type":"item.started","item":{"type":"command_execution","id":"first","command":"npm test"}});
        let call = push(command.clone(), 2);
        let selection = Selection {
            subject: start.session.id.clone(),
            baseline: None,
            focus: None,
        };
        store.append_events(consent, &[start, call], 2).unwrap();
        let other = match case {
            "duplicate" => Some(command),
            "interleaved" => Some(
                json!({"type":"item.started","item":{"type":"command_execution","id":"second","command":"npm run build"}}),
            ),
            "missing" | "gap" => Some(json!({})),
            "turn" => Some(json!({"type":"turn.started"})),
            "grant" => {
                store.set_activity_consent(false).unwrap();
                consent = store.set_activity_consent(true).unwrap();
                None
            }
            _ => None,
        };
        if let Some(other) = other {
            let middle = push(other, 3);
            if case != "missing" {
                store.append_events(consent, &[middle], 3).unwrap();
            }
        }
        let tool = if case == "mismatch" {
            "web_search"
        } else {
            "command_execution"
        };
        let end = push(
            json!({"type":"item.completed","item":{"type":tool,"id":"first","status":"denied"}}),
            4,
        );
        store.append_events(consent, &[end], 4).unwrap();
        let linked = matches!(case, "plain" | "interleaved");
        let report = store.investigate(&selection, 5).unwrap();
        assert_eq!(
            report.subject.focus().invocation_start.is_some(),
            linked,
            "{case}"
        );
        assert_eq!(
            report.subject.focus().command,
            linked.then_some(Command::Test),
            "{case}"
        );
        let inbox = store.inbox(5, None).unwrap();
        let denied = inbox
            .groups
            .iter()
            .find(|g| g.rule == Rule::Denied)
            .unwrap();
        assert_eq!(denied.examples[0].related.is_some(), linked, "{case}");
        if linked {
            assert_eq!(denied.examples[0].related.as_ref().unwrap().sequence, 2);
        }
    }
}

#[test]
fn claude_does_not_attach_a_stale_tool_category_to_a_result_after_a_gap() {
    let home = tempdir().unwrap();
    let mut adapter = Adapter::new(
        Runtime::ClaudeCode,
        agentbase_backend::model::Workspace::new(home.path(), None),
    )
    .unwrap();
    for (i,row) in [
        json!({"type":"system","subtype":"init","session_id":"session"}),
        json!({"type":"assistant","session_id":"session","message":{"content":[{"type":"tool_use","id":"call","name":"Read"}]}}),
        json!({"type":"unknown","session_id":"session"}),
        json!({"type":"user","session_id":"session","message":{"content":[{"type":"tool_result","tool_use_id":"call"}]}}),
    ].into_iter().enumerate() {
        let event = adapter.ingest(&serde_json::to_vec(&row).unwrap(), i as u64).unwrap().remove(0);
        if i==2 { assert_eq!(event.kind,Kind::Gap); }
        if i==3 {
            assert_eq!(event.kind,Kind::ToolResult);
            assert!(event.invocation_id.is_some());
            assert_eq!(event.tool,None);
        }
    }
}
