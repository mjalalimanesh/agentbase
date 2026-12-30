use agentbase_backend::{model::Workspace, traces::*};
use serde_json::{Value, json};
use std::path::Path;

const DEMO: &str = include_str!("../../../packages/frontend/src/lib/examples/workflow.json");
const OTLP: &str = include_str!("fixtures/traces/otlp.json");

fn ws() -> Workspace {
    Workspace::new(Path::new("/private/fixture"), None)
}
fn demo() -> Value {
    serde_json::from_str(DEMO).unwrap()
}
fn parse(v: &Value) -> Result<Trace, TraceError> {
    project(&ws(), &v.to_string())
}
fn graph(v: &Value) -> Graph {
    assemble(&parse(v).unwrap())
}
fn resolved(g: &Graph, kind: LinkKind) -> usize {
    g.relationships
        .iter()
        .filter(|r| r.link.kind == kind && r.state == LinkState::Recorded)
        .count()
}

#[test]
fn two_native_traces_have_explicit_handoffs_and_a_visible_missing_destination() {
    let mut v = demo();
    let original = parse(&v).unwrap();
    let g = assemble(&original);
    assert_eq!(g.spans.len(), 12);
    assert_eq!(g.spans[0].role, Role::Agent);
    assert_eq!(g.spans[0].outcome, Outcome::Finished);
    assert_eq!(g.spans[0].duration(), Some(10000));
    assert_eq!(resolved(&g, LinkKind::Parent), 9);
    for kind in [
        LinkKind::Handoff,
        LinkKind::Message,
        LinkKind::Delegation,
        LinkKind::Dependency,
        LinkKind::Retry,
    ] {
        assert_eq!(resolved(&g, kind), 1);
    }
    assert_eq!(
        g.relationships
            .iter()
            .filter(|e| e.state == LinkState::Inferred)
            .count(),
        1
    );
    assert_eq!(g.gaps.len(), 1);
    assert_eq!(g.work_links.len(), 13);
    for r in &g.relationships {
        assert_eq!(g.work_links.contains(&r.link.id), r.carries_work());
    }
    assert_eq!(g.gaps[0].reason, Reason::UnobservedHandoff);
    assert_eq!(g.findings.len(), 2);
    let attempts: Vec<_> = g
        .spans
        .iter()
        .filter(|s| s.stage == Some(Stage::Test))
        .collect();
    assert_eq!(attempts[0].task, attempts[1].task);
    assert_ne!(attempts[0].attempt_id, attempts[1].attempt_id);
    assert_eq!(attempts[0].outcome, Outcome::Failed);
    let safe = serde_json::to_string(&g).unwrap();
    for private in [
        "Example coordinator",
        "Synthetic",
        "example-change",
        "trace_",
        "span_",
        "00000000-0000",
        "fixture-policy",
        "Unobserved",
    ] {
        assert!(!safe.contains(private));
    }
    v["sources"][0]["spans"].as_array_mut().unwrap().reverse();
    v["extra"] = json!({"untrusted":"PRIVATE"});
    v["sources"][1]["spans"][2]["extra"] = json!({"metadata":{"untrusted":"PRIVATE"}});
    v["details"][0]["extension"] = json!("PRIVATE");
    assert_eq!(parse(&v).unwrap(), original);
    let other = Workspace::new(Path::new("/another"), None);
    let scoped = project(&other, DEMO).unwrap();
    assert_ne!(original.id, scoped.id);
    assert!(
        !original
            .spans
            .keys()
            .any(|id| scoped.spans.contains_key(id))
    );
}

#[test]
fn otel_json_export_preserves_reference_and_token_semantics_without_names_or_body() {
    let mut v: Value = serde_json::from_str(OTLP).unwrap();
    let g = graph(&v);
    assert_eq!(g.spans[1].role, Role::Model);
    assert_eq!(g.spans[1].duration(), Some(1020));
    assert_eq!(g.spans[1].measurements[0].values.tokens, Some(28));
    assert_eq!(g.spans[1].outcome, Outcome::Failed);
    assert_eq!(resolved(&g, LinkKind::Reference), 1);
    assert_eq!(resolved(&g, LinkKind::Parent), 1);
    assert_eq!(
        g.relationships.iter().filter(|r| r.carries_work()).count(),
        1
    );
    assert!(!serde_json::to_string(&g).unwrap().contains("PRIVATE"));
    v["sources"][0]["spans"][0]["spanId"] = json!("0000000000000000");
    assert_eq!(parse(&v).unwrap_err(), TraceError::Identifier);
}

#[test]
fn timing_errors_dont_fabricate_durations_or_suppress_relationships() {
    let mut v = demo();
    let rows = &mut v["sources"][0]["spans"];
    rows[0]["started_at"] = json!("2026-01-01T01:00:01.000+01:00");
    rows[1]["ended_at"] = json!("2026-01-01T00:00:00.100Z");
    rows[2]["started_at"] = json!("2026-01-01T00:00:09.999");
    let g = graph(&v);
    assert_eq!(resolved(&g, LinkKind::Parent), 9);
    assert!(
        g.relationships
            .iter()
            .any(|e| e.timing_mismatch && e.state == LinkState::Recorded)
    );
    let model = g
        .spans
        .iter()
        .find(|s| s.role == Role::Model && s.format == Format::AgentsSdk)
        .unwrap();
    assert!(model.duration().is_none());
    assert!(
        g.gaps
            .iter()
            .any(|gap| gap.reason == Reason::TimingMismatch && gap.span == model.id)
    );
    let unzoned = g
        .spans
        .iter()
        .find(|s| s.gaps.contains(&SourceGap::UnzonedTime))
        .unwrap();
    assert!(unzoned.start_ms.is_none());
}

#[test]
fn missing_parents_cyclic_branches_and_competing_recipients_remain_unresolved() {
    let mut v = demo();
    v["sources"][1]["spans"][1]["parent_run_id"] = json!("f1234567-89ab-cdef-0123-123456789abc");
    let mut other = v["links"][0].clone();
    other["to"] = json!("worker/reviewer");
    other["id"] = json!("alternative");
    v["links"].as_array_mut().unwrap().push(other);
    let g = graph(&v);
    assert_eq!(resolved(&g, LinkKind::Handoff), 0);
    assert_eq!(
        g.relationships
            .iter()
            .filter(|r| r.reason == Some(Reason::AmbiguousHandoff))
            .count(),
        2
    );
    assert!(
        g.relationships
            .iter()
            .any(|r| r.reason == Some(Reason::MissingSource))
    );
    assert_eq!(
        g.gaps
            .iter()
            .filter(|g| g.reason == Reason::UnobservedHandoff)
            .count(),
        2
    );
    let mut v = demo();
    let mut reverse = v["links"][3].clone();
    reverse["from"] = v["links"][3]["to"].clone();
    reverse["to"] = v["links"][3]["from"].clone();
    reverse["id"] = json!("cycle");
    v["links"].as_array_mut().unwrap().push(reverse);
    v["details"][8]["attempt"] = json!(1);
    let g = graph(&v);
    assert_eq!(
        g.relationships
            .iter()
            .filter(|r| r.reason == Some(Reason::Cycle))
            .count(),
        2
    );
    assert!(
        g.relationships
            .iter()
            .any(|r| r.reason == Some(Reason::InvalidRetry))
    );
    assert_eq!(resolved(&g, LinkKind::Dependency), 0);
}

#[test]
fn reject_ambiguous_fields_wrong_versions_and_foreign_namespaces() {
    assert_eq!(
        project(&ws(), r#"{"version":1,"version":1}"#).unwrap_err(),
        TraceError::Document
    );
    let mut value = demo();
    value["version"] = json!(2);
    assert_eq!(parse(&value).unwrap_err(), TraceError::Version);
    value = demo();
    value["sources"][0]["spans"][2]["trace_id"] = json!("trace_other");
    assert_eq!(parse(&value).unwrap_err(), TraceError::Reference);
    value = demo();
    value["links"][0]["from"] = json!("alien/unknown");
    assert_eq!(parse(&value).unwrap_err(), TraceError::Reference);
    value = demo();
    let mut repeated = value["sources"][0]["spans"][0].clone();
    repeated["error"] = json!({"message":"PRIVATE"});
    value["sources"][0]["spans"]
        .as_array_mut()
        .unwrap()
        .push(repeated);
    assert_eq!(parse(&value).unwrap_err(), TraceError::Ambiguous);
    value = demo();
    value["details"][1]["measurement"]["costMicrosUsd"] = json!(u64::MAX);
    assert_eq!(parse(&value).unwrap_err(), TraceError::Number);
    assert_eq!(
        project(&ws(), &" ".repeat(MAX_BYTES + 1)).unwrap_err(),
        TraceError::Limit
    );
}

#[test]
fn multi_source_totals_use_intervals_and_respect_inclusive_provider_usage() {
    let analysis = analyze(&graph(&demo()));
    assert_eq!(analysis.timing.elapsed_ms, Some(10_000));
    assert_eq!(analysis.timing.covered_ms, Some(10_000));
    assert!(analysis.timing.uncovered.is_empty());
    assert_eq!(analysis.timing.summed_work_ms, Some(14_900));
    assert_eq!(analysis.timing.spans[0].self_ms, Some(600));
    assert!(analysis.timing.partial);
    assert_eq!(analysis.charges.tokens.value, Some(400));
    // One nested model total and two explicit zero-token tool reports.
    assert_eq!(analysis.charges.tokens.suppressed, 3);
    assert_eq!(analysis.charges.cpu_ms.value, Some(335));
    assert_eq!(analysis.charges.cost_micros_usd.value, Some(2400));
    assert!(analysis.charges.cost_micros_usd.partial);
    assert_eq!(analysis.tools.total, 3);
    assert_eq!(analysis.patterns.len(), 2);
    assert!(
        analysis
            .patterns
            .iter()
            .any(|p| p.kind == PatternKind::RepeatedFailure && p.spans.len() == 2)
    );
    assert!(
        analysis
            .patterns
            .iter()
            .any(|p| p.kind == PatternKind::DependencyWait && p.duration_ms == Some(1300))
    );
}

fn native(spans: Value, details: Value) -> Value {
    json!({"version":1,"traceId":"local","sources":[{
        "id":"a","format":"agentbase","traceId":"first","spans":spans
    }],"details":details})
}

#[test]
fn nested_unknown_timing_hidden_intervals_and_unmeasured_totals_are_distinct() {
    let mut v = native(
        json!([
            {"id":"parent","parentId":null,"role":"workflow","startMs":0,"endMs":100,"outcome":"succeeded"},
            {"id":"child","parentId":"parent","role":"agent","outcome":"unknown"},
            {"id":"one","parentId":"child","role":"tool","startMs":10,"endMs":55,"outcome":"succeeded"},
            {"id":"two","parentId":"child","role":"tool","startMs":30,"endMs":65,"outcome":"succeeded"},
            {"id":"other","parentId":null,"role":"model","startMs":150,"endMs":170,"outcome":"finished"}
        ]),
        json!([]),
    );
    let a = analyze(&graph(&v));
    assert_eq!(a.timing.elapsed_ms, Some(170));
    assert_eq!(a.timing.covered_ms, Some(120));
    assert_eq!(a.timing.uncovered.len(), 1);
    let gap = &a.timing.uncovered[0];
    assert_eq!((gap.start_ms, gap.end_ms), (100, 150));
    let g = graph(&v);
    assert_eq!(gap.after, g.spans[0].id);
    assert_eq!(gap.before, g.spans[3].id);
    let record = audit(&g, &a, &assess(&g));
    assert!(record.contains("100 to 150 · after"));
    assert!(!record.contains("DependencyWait"));
    assert_eq!(a.timing.summed_work_ms, Some(145));
    assert_eq!(a.timing.spans[0].self_ms, Some(45));
    assert!(a.timing.partial);
    assert_eq!(a.charges.tokens.value, None);
    v["details"] = json!([{"span":"a/one","measurement":{"id":"one","scope":"direct","tokens":0}}]);
    let a = analyze(&graph(&v));
    assert_eq!(a.charges.tokens.value, Some(0));
    assert!(a.charges.tokens.partial);
    assert_eq!(a.charges.cpu_ms.value, None);
}

#[test]
fn duplicated_charges_conflicts_and_parallel_tools_have_conservative_totals() {
    let mut v = native(
        json!([
            {"id":"first","parentId":null,"role":"tool","startMs":0,"endMs":100,"outcome":"succeeded"},
            {"id":"second","parentId":null,"role":"tool","startMs":20,"endMs":80,"outcome":"succeeded"}
        ]),
        json!([
            {"span":"a/first","tool":"read","callId":"same","measurement":{"id":"shared","scope":"direct","costMicrosUsd":5}},
            {"span":"a/second","tool":"read","callId":"same","measurement":{"id":"shared","scope":"direct","costMicrosUsd":5}}
        ]),
    );
    let a = analyze(&graph(&v));
    assert_eq!(a.tools.total, 1);
    assert_eq!(a.tools.repeated_ids, 1);
    assert!(a.timing.partial);
    assert_eq!(a.timing.summed_work_ms, None);
    assert_eq!(a.charges.cost_micros_usd.value, Some(5));
    assert_eq!(a.charges.cost_micros_usd.contributors.len(), 1);
    assert!(!a.charges.cost_micros_usd.partial);
    v["details"][1]["measurement"]["costMicrosUsd"] = json!(7);
    let a = analyze(&graph(&v));
    assert_eq!(a.charges.cost_micros_usd.value, None);
    assert_eq!(a.charges.cost_micros_usd.conflicts, 1);
    assert!(a.charges.cost_micros_usd.partial);
    v["sources"][0]["spans"][1]["parentId"] = json!("first");
    v["details"][0]["measurement"] = json!({"id":"rollup","scope":"inclusive","costMicrosUsd":4});
    let a = analyze(&graph(&v));
    assert!(a.charges.cost_micros_usd.partial);
    assert_eq!(a.charges.cost_micros_usd.value, None);
}

#[test]
fn watermark_and_budget_required_for_stalls_expected_retries_and_slow_work_are_controls() {
    let mut v = demo();
    v["links"][1]["planned"] = json!(true);
    v["links"][3]["waitMs"] = json!(90);
    assert!(analyze(&graph(&v)).patterns.is_empty());
    let mut v = native(
        json!([
            {"id":"slow","parentId":null,"role":"workflow","startMs":0,"endMs":800000,"outcome":"succeeded"},
            {"id":"current","parentId":null,"role":"agent","startMs":0,"outcome":"open"},
            {"id":"silent","parentId":null,"role":"agent","startMs":0,"outcome":"open"}
        ]),
        json!([
            {"span":"a/slow","budgetMs":900000,"lastProgressMs":0},
            {"span":"a/current","budgetMs":10000,"lastProgressMs":799999},
            {"span":"a/silent","budgetMs":10000,"lastProgressMs":1000}
        ]),
    );
    assert!(analyze(&graph(&v)).patterns.is_empty());
    v["observedThroughMs"] = json!(800000);
    let a = analyze(&graph(&v));
    assert_eq!(a.patterns.len(), 1);
    assert_eq!(a.patterns[0].kind, PatternKind::PossibleStall);
    assert_eq!(a.patterns[0].duration_ms, Some(799000));
    let g = graph(&v);
    let record = audit(&g, &a, &assess(&g));
    assert!(record.contains("PossibleStall"));
    assert!(record.contains("Source cutoff 800000"));
    assert!(record.contains("Last progress 1000 · budget 10000 ms"));
}

#[test]
fn identical_operation_requires_distinct_successful_calls_in_the_same_attempt() {
    let mut v = native(json!([]), json!([]));
    for i in 0..3 {
        v["sources"][0]["spans"].as_array_mut().unwrap().push(json!({
            "id":i.to_string(),"parentId":null,"role":"tool","startMs":i,"endMs":i+1,"outcome":"succeeded"
        }));
        v["details"].as_array_mut().unwrap().push(json!({
            "span":format!("a/{i}"),"tool":"read","taskId":"lookup","attempt":1,"operationId":"same","callId":i.to_string()
        }));
    }
    assert_eq!(
        analyze(&graph(&v)).patterns[0].kind,
        PatternKind::RepeatedTool
    );
    v["details"][2]["attempt"] = json!(2);
    assert!(analyze(&graph(&v)).patterns.is_empty());
    v["details"][2]["attempt"] = json!(1);
    v["details"][2]["callId"] = json!("1");
    assert!(analyze(&graph(&v)).patterns.is_empty());
}

#[test]
fn delegation_incident_links_external_findings_and_omits_unrelated_activity() {
    let g = graph(&demo());
    let security = assess(&g);
    assert_eq!(security.transfers.len(), 2);
    let expansion = security
        .transfers
        .iter()
        .find(|t| t.severity.is_some())
        .unwrap();
    assert_eq!(
        expansion.risks,
        [Risk::UnexpectedExpansion, Risk::ExpansionUsed]
    );
    assert!(
        expansion
            .unexpected
            .as_ref()
            .unwrap()
            .contains(&Capability::WriteProject)
    );
    assert_eq!(expansion.exercised.as_ref().unwrap().len(), 1);
    assert!(
        expansion
            .exercised
            .as_ref()
            .unwrap()
            .contains(&Capability::Network)
    );
    assert_eq!(security.incidents.len(), 1);
    let review = &security.incidents[0];
    assert_eq!(review.severity, Severity::High);
    assert_eq!(review.anchors.len(), 2);
    assert_eq!(review.findings.len(), 2);
    assert_eq!(review.transfers.len(), 1);
    assert_eq!(review.downstream.len(), 5);
    assert!(review.partial);
    assert!(
        g.spans
            .iter()
            .filter(|s| s.format == Format::AgentsSdk)
            .all(|s| !review.downstream.contains(&s.id))
    );
    assert!(!review.paths.iter().any(|id| {
        g.relationships
            .iter()
            .any(|r| r.link.id == *id && !r.carries_work())
    }));
    let report = audit(&g, &analyze(&g), &security);
    for forbidden in [
        "176722560",
        "2026-01-01",
        "PRIVATE",
        "Example ",
        "Synthetic",
        "fixture-",
        "trace_",
        "span_",
        "00000000-0000",
        "check-output",
        "/private",
    ] {
        assert!(!report.contains(forbidden));
    }
    assert!(report.contains("UnobservedHandoff"));
    assert!(report.contains("Reported wait 1300 ms"));
    assert!(report.contains("Stage Test"));
    for pattern in analyze(&g).patterns {
        let row = report
            .lines()
            .find(|line| line.starts_with(&format!("{:?} · spans", pattern.kind)))
            .unwrap();
        for id in pattern.spans.iter().chain(&pattern.link) {
            assert!(row.contains(&id.as_str()[..16]));
        }
    }
    for id in review
        .anchors
        .iter()
        .chain(&review.downstream)
        .chain(&review.paths)
        .chain(&review.findings)
        .chain(&review.transfers)
    {
        assert!(report.matches(&id.as_str()[..16]).count() >= 2);
    }
    assert_eq!(report, audit(&g, &analyze(&g), &security));
}

#[test]
fn proposed_or_missing_handoffs_cannot_expand_incident_scope() {
    let mut v = demo();
    v["links"][0]["proposed"] = json!(true);
    v["findings"] = json!([]);
    let g = graph(&v);
    let security = assess(&g);
    assert!(security.incidents.is_empty());
    assert_eq!(security.transfers.len(), 1);
    v["links"][0]["to"] = Value::Null;
    v["findings"] = json!([{"id":"orphan","source":"external","severity":"high","signal":"sensitiveAccess","span":"worker/missing"}]);
    let g = graph(&v);
    let security = assess(&g);
    assert!(security.incidents.is_empty());
    assert_eq!(security.unresolved_findings.len(), 1);
    assert!(audit(&g, &analyze(&g), &security).contains("span missing"));
}

#[test]
fn shared_consumer_is_not_evidence_of_shared_incident() {
    let mut v = native(
        json!([
            {"id":"one","parentId":null,"role":"agent","startMs":0,"endMs":1,"outcome":"succeeded"},
            {"id":"two","parentId":null,"role":"agent","startMs":0,"endMs":1,"outcome":"succeeded"},
            {"id":"consumer","parentId":null,"role":"agent","startMs":3,"endMs":4,"outcome":"succeeded"}
        ]),
        json!([]),
    );
    v["links"] = json!([
        {"id":"first","kind":"dependency","from":"a/one","to":"a/consumer"},
        {"id":"second","kind":"dependency","from":"a/two","to":"a/consumer"},
        {"id":"contact","kind":"message","from":"a/one","to":"a/two"}
    ]);
    v["findings"] = json!([
        {"id":"same","source":"one","severity":"medium","signal":"sensitiveAccess","span":"a/one"},
        {"id":"same","source":"two","severity":"low","signal":"policyViolation","span":"a/two"}
    ]);
    let s = assess(&graph(&v));
    assert_eq!(s.incidents.len(), 2);
    assert_eq!(s.incidents[0].downstream, s.incidents[1].downstream);
    assert_eq!(s.incidents[0].downstream.len(), 1);
    assert!(!s.incidents[0].partial);
    v["links"][2]["kind"] = json!("dependency");
    assert_eq!(assess(&graph(&v)).incidents.len(), 1);
}

#[test]
fn unknown_grants_are_distinct_from_denial_and_reviewed_growth() {
    let mut v = demo();
    v["details"][5]["grants"] = Value::Null;
    v["findings"] = json!([]);
    let s = assess(&graph(&v));
    assert!(s.incidents.is_empty());
    assert!(s.transfers.iter().all(|t| t.expanded.is_none()));
    v["details"][5]["grants"] = json!(["network", "readProject", "delegate"]);
    v["links"][0]["expectedGrants"] = json!(["readProject", "delegate", "network"]);
    assert!(assess(&graph(&v)).incidents.is_empty());
    v["details"][5]["used"] = json!(["network", "secrets"]);
    let s = assess(&graph(&v));
    assert_eq!(s.incidents.len(), 1);
    assert!(
        s.transfers
            .iter()
            .any(|t| t.risks == [Risk::UseOutsideGrant, Risk::SensitiveCombination])
    );
}

#[test]
fn a_single_handoff_cannot_certify_competing_deliveries_or_grants() {
    let mut v = native(
        json!([
            {"id":"source","parentId":null,"role":"agent","startMs":1,"endMs":10,"outcome":"finished"},
            {"id":"relay","parentId":"source","role":"handoff","startMs":2,"endMs":3,"outcome":"finished"},
            {"id":"one","parentId":null,"role":"agent","startMs":3,"endMs":4,"outcome":"finished"},
            {"id":"two","parentId":null,"role":"agent","startMs":5,"endMs":6,"outcome":"finished"}
        ]),
        json!([
            {"span":"a/source","grants":[]},
            {"span":"a/one","grants":["secrets"],"used":["secrets"]}
        ]),
    );
    v["links"] = json!([
        {"id":"first","from":"a/source","via":"a/relay","kind":"handoff","to":"a/one","expectedGrants":[]},
        {"id":"second","from":"a/relay","kind":"handoff","to":"a/two"}
    ]);
    v["findings"] = json!([
        {"source":"monitor","id":"flag","span":"a/source","severity":"medium","signal":"permissionChange"}
    ]);
    let ambiguous = |v: &Value| {
        let g = graph(v);
        assert_eq!(resolved(&g, LinkKind::Handoff), 0);
        assert_eq!(g.work_links.len(), 1);
        assert!(
            g.relationships
                .iter()
                .any(|e| e.reason == Some(Reason::AmbiguousHandoff))
        );
        assert!(
            g.gaps
                .iter()
                .any(|gap| gap.reason == Reason::UnobservedHandoff)
        );
        let review = assess(&g);
        assert!(review.transfers.is_empty());
        assert_eq!(review.incidents[0].downstream.len(), 1); // Only the native child.
        assert!(review.incidents[0].partial);
    };
    ambiguous(&v);
    v["links"][0]["from"] = json!("a/relay");
    v["links"][0]["via"] = Value::Null;
    ambiguous(&v);
    v["links"][0]["from"] = json!("a/source");
    v["links"][0]["via"] = json!("a/relay");
    v["links"][1]["to"] = json!("a/missing");
    ambiguous(&v);
    assert!(
        graph(&v)
            .relationships
            .iter()
            .any(|e| e.reason == Some(Reason::MissingTarget))
    );
    // A null recipient makes no competing claim.
    v["links"][1]["to"] = Value::Null;
    assert_eq!(resolved(&graph(&v), LinkKind::Handoff), 1);
    v["links"][1]["to"] = json!("a/one");
    v["links"][1]["expectedGrants"] = json!(["secrets"]);
    ambiguous(&v);

    // A suggestion cannot invalidate an explicit delivery.
    v["links"][1]["proposed"] = json!(true);
    assert_eq!(resolved(&graph(&v), LinkKind::Handoff), 1);
    assert_eq!(
        assess(&graph(&v)).transfers[0].severity,
        Some(Severity::High)
    );
    // Distinct deliveries by the same agent need no shared carrier.
    v["links"][1] = json!({"id":"direct","from":"a/source","kind":"handoff","to":"a/two"});
    v["links"][0]["via"] = Value::Null;
    assert_eq!(resolved(&graph(&v), LinkKind::Handoff), 2);
}

#[test]
fn coverage_accounts_for_touching_nested_disjoint_and_unknown_intervals() {
    // Compare the sweep with a direct union of individual milliseconds for
    // every subset. A point has an instant but adds no observed duration.
    let candidates = [
        (5, 10),
        (6, 7),
        (4, 8),
        (10, 15),
        (16, 18),
        (20, 20),
        (22, 23),
    ];
    for mask in 0..(1 << candidates.len()) {
        let mut rows = vec![
            json!({"id":"open","parentId":null,"role":"agent","startMs":2,"outcome":"open"}),
            json!({"id":"invalid","parentId":null,"role":"model","startMs":35,"endMs":1,"outcome":"failed"}),
        ];
        let mut expected = [false; 24];
        for (i, (start, end)) in candidates.into_iter().enumerate() {
            if mask & (1 << i) != 0 {
                rows.push(json!({"id":i.to_string(),"parentId":null,"role":"tool","startMs":start,"endMs":end,"outcome":"finished"}));
                expected[start..end].fill(true);
            }
        }
        let mut g = graph(&native(json!(rows), json!([])));
        g.spans.reverse();
        let t = analyze(&g).timing;
        assert!(t.partial);
        if mask == 0 {
            assert!(t.uncovered.is_empty());
            assert_eq!(t.covered_ms, None);
            assert_eq!(t.elapsed_ms, None);
            continue;
        }
        assert_eq!(
            t.covered_ms,
            Some(expected.iter().filter(|x| **x).count() as u64)
        );
        let mut unobserved = 0;
        for gap in &t.uncovered {
            assert!(gap.start_ms < gap.end_ms);
            assert!(
                g.spans
                    .iter()
                    .any(|s| s.id == gap.after && s.end_ms == Some(gap.start_ms))
            );
            assert!(
                g.spans
                    .iter()
                    .any(|s| s.id == gap.before && s.start_ms == Some(gap.end_ms))
            );
            let window = &expected[gap.start_ms as usize..gap.end_ms as usize];
            assert!(window.iter().all(|seen| !seen));
            unobserved += gap.end_ms - gap.start_ms;
        }
        assert_eq!(t.elapsed_ms, Some(t.covered_ms.unwrap() + unobserved));
    }
}
