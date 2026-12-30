#![cfg(unix)]
use agentbase_backend::model::Workspace;
use agentbase_backend::storage::Store;
use agentbase_backend::traces::{Change, Import, MAX_TRACES, TraceError};
use serde_json::{Value, json};
use std::path::Path;
use tempfile::tempdir;

const DAY: u64 = 86_400_000;
const DEMO: &str = include_str!("../../../packages/frontend/src/lib/examples/workflow.json");

fn ws(name: &str) -> Workspace {
    Workspace::new(Path::new(name), None)
}
fn input(store: &mut Store, text: &str, now: u64) -> Import {
    Import {
        project: store.traces(now).unwrap().project,
        document: text.to_owned(),
        keep_days: 7,
        review_sensitive: true,
    }
}
fn one() -> Value {
    json!({"version":1,"traceId":"test","sources":[
        {"id":"api","format":"agentbase","traceId":"PRIVATE-id","spans":[
            {"id":"entry","parentId":null,"role":"agent","outcome":"open","startMs":5,"input":"PRIVATE"}
        ]}],"observedThroughMs":100,"details":[{"span":"api/entry","budgetMs":30,"lastProgressMs":10}]})
}

#[test]
fn consent_preview_atomic_import_replay_purge_and_recovery() {
    let root = tempdir().unwrap();
    let scope = ws("/one");
    let mut s = Store::open(root.path(), &scope).unwrap();
    let mut batch = input(&mut s, DEMO, 20);
    batch.review_sensitive = false;
    assert!(matches!(
        s.preview_trace(&batch, 20),
        Err(TraceError::Consent)
    ));
    batch.review_sensitive = true;
    batch.keep_days = 2;
    assert!(matches!(
        s.preview_trace(&batch, 20),
        Err(TraceError::Retention)
    ));
    batch.keep_days = 1;
    let p = s.preview_trace(&batch, 20).unwrap();
    assert_eq!(p.change, Change::Create);
    assert_eq!(p.added_spans, 12);
    assert!(s.traces(20).unwrap().records.is_empty());
    batch.keep_days = 30;
    assert!(matches!(
        s.import_trace(&batch, &p.review, 21),
        Err(TraceError::Stale)
    ));
    batch.keep_days = 1;
    let first = s.import_trace(&batch, &p.review, 22).unwrap();
    assert_eq!(first.expires_at, DAY + 22);
    assert_eq!(first.incidents, 1);
    let audit = p.report.audit;
    drop(s);
    let mut s = Store::open(root.path(), &scope).unwrap();
    let d = s.trace(&batch.project, &first.id, 500).unwrap();
    assert_eq!(d.summary, first);
    assert_eq!(d.report.audit, audit);
    assert_eq!(s.import_trace(&batch, &p.review, 501).unwrap(), first);
    batch.keep_days = 30;
    let replay = s.preview_trace(&batch, 502).unwrap();
    assert_eq!(replay.change, Change::Replay);
    assert_eq!(replay.keep_days, 1);
    assert_eq!(first, s.import_trace(&batch, &replay.review, 502).unwrap());
    s.delete_trace(&batch.project, &first.id, &first.revision, 503)
        .unwrap();
    assert!(matches!(
        s.trace(&batch.project, &first.id, 504),
        Err(TraceError::Missing)
    ));
    assert!(matches!(
        s.import_trace(&batch, &replay.review, 505),
        Err(TraceError::Stale)
    ));
    let p = s.preview_trace(&batch, 506).unwrap();
    let next = s.import_trace(&batch, &p.review, 507).unwrap();
    assert_eq!(next.expires_at, 30 * DAY + 507);
    assert_eq!(first.id, next.id);
    assert_ne!(first.revision, next.revision);
    assert!(matches!(
        s.delete_trace(&batch.project, &next.id, &first.revision, 508),
        Err(TraceError::Stale)
    ));
    assert_eq!(
        s.trace(&batch.project, &next.id, 509).unwrap().report.audit,
        audit
    );
    assert!(s.traces(next.expires_at).unwrap().records.is_empty());
}

#[test]
fn later_batches_complete_open_spans_without_replacing_final_outcomes() {
    let root = tempdir().unwrap();
    let scope = ws("/one");
    let mut a = Store::open(root.path(), &scope).unwrap();
    let mut b = Store::open(root.path(), &scope).unwrap();
    let mut value = one();
    let initial = input(&mut a, &value.to_string(), 10);
    let p = a.preview_trace(&initial, 10).unwrap();
    assert_eq!(p.report.analysis.patterns.len(), 1);
    let first = a.import_trace(&initial, &p.review, 11).unwrap();
    value["details"][0]["lastProgressMs"] = json!(90);
    let fresh = input(&mut a, &value.to_string(), 12);
    let p = a.preview_trace(&fresh, 12).unwrap();
    assert_eq!(p.change, Change::Extend);
    assert_eq!(p.updated_spans, 1);
    assert!(p.report.analysis.patterns.is_empty());
    let mut other = one();
    other["traceId"] = json!("another");
    let other = input(&mut b, &other.to_string(), 12);
    let copy = b.preview_trace(&other, 12).unwrap();
    b.import_trace(&other, &copy.review, 13).unwrap();
    assert!(matches!(
        a.import_trace(&fresh, &p.review, 14),
        Err(TraceError::Stale)
    ));
    let p = a.preview_trace(&fresh, 15).unwrap();
    a.import_trace(&fresh, &p.review, 15).unwrap();
    value["sources"][0]["spans"][0]["endMs"] = json!(105);
    value["sources"][0]["spans"][0]["outcome"] = json!("failed");
    value["observedThroughMs"] = json!(110);
    let closed = input(&mut a, &value.to_string(), 18);
    let p = a.preview_trace(&closed, 18).unwrap();
    let end = a.import_trace(&closed, &p.review, 19).unwrap();
    assert_eq!(end.failures, 1);
    assert_eq!(first.expires_at, end.expires_at);
    assert_eq!(
        a.preview_trace(&initial, 20).unwrap().change,
        Change::Replay
    );
    value["sources"][0]["spans"][0]["outcome"] = json!("succeeded");
    let conflict = input(&mut a, &value.to_string(), 20);
    assert!(matches!(
        a.preview_trace(&conflict, 21),
        Err(TraceError::Conflict)
    ));
    assert_eq!(
        a.trace(&closed.project, &first.id, 22).unwrap().summary,
        end
    );
    let path = root
        .path()
        .join(".skillhub/agentbase")
        .join(scope.resource("storage/v1").as_str())
        .join("history.sqlite3");
    assert!(
        !std::fs::read(path)
            .unwrap()
            .windows(7)
            .any(|part| part == b"PRIVATE")
    );
}

#[test]
fn size_limits_and_workspace_binding_apply_to_every_operation() {
    let root = tempdir().unwrap();
    let mut s = Store::open(root.path(), &ws("/one")).unwrap();
    let mut other = Store::open(root.path(), &ws("/two")).unwrap();
    let mut value = one();
    let mut batch = input(&mut s, &value.to_string(), 10);
    for i in 0..MAX_TRACES {
        value["traceId"] = json!(i.to_string());
        batch.document = value.to_string();
        let p = s.preview_trace(&batch, 10).unwrap();
        s.import_trace(&batch, &p.review, 10).unwrap();
    }
    let list = s.traces(11).unwrap();
    assert_eq!(list.records.len(), MAX_TRACES);
    let first = &list.records[0];
    let existing = s.preview_trace(&batch, 11).unwrap();
    assert_eq!(existing.change, Change::Replay);
    batch.document = DEMO.to_owned();
    assert!(matches!(
        s.preview_trace(&batch, 11),
        Err(TraceError::Limit)
    ));
    assert!(matches!(
        other.preview_trace(&batch, 11),
        Err(TraceError::Scope)
    ));
    assert!(matches!(
        other.import_trace(&batch, &existing.review, 11),
        Err(TraceError::Scope)
    ));
    assert!(matches!(
        other.delete_trace(&batch.project, &first.id, &first.revision, 11),
        Err(TraceError::Scope)
    ));
    assert!(matches!(
        other.trace(&batch.project, &first.id, 11),
        Err(TraceError::Scope)
    ));
    let local = other.traces(12).unwrap();
    assert!(matches!(
        other.trace(&local.project, &first.id, 12),
        Err(TraceError::Missing)
    ));
    s.delete_trace(&batch.project, &first.id, &first.revision, 13)
        .unwrap();
    assert!(s.preview_trace(&batch, 14).is_ok());
    assert!(s.traces(7 * DAY + 10).unwrap().records.is_empty());
}
