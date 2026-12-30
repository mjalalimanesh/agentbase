//! Deterministic, relative-time audit export. No paths, absolute timestamps,
//! provider strings, free-form input or host identifiers enter this renderer.
use super::*;
use crate::model::ResourceId;
use std::collections::BTreeSet;
use std::fmt::Write;

fn short(id: &ResourceId) -> &str {
    &id.as_str()[..16]
}

fn list(ids: &BTreeSet<ResourceId>) -> String {
    if ids.is_empty() {
        return "none recorded".into();
    }
    ids.iter().map(short).collect::<Vec<_>>().join(", ")
}

fn grants(caps: Option<&BTreeSet<Capability>>) -> String {
    use Capability::*;
    let Some(set) = caps else {
        return "unknown".into();
    };
    if set.is_empty() {
        return "none reported".into();
    }
    set.iter()
        .map(|v| match v {
            ReadProject => "project read",
            WriteProject => "project write",
            OutsideProject => "outside project",
            Shell => "shell",
            Network => "network",
            Secrets => "secrets",
            Delegate => "delegation",
            Admin => "admin",
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn number(n: Option<u64>) -> String {
    n.map_or_else(|| "unknown".into(), |n| n.to_string())
}

fn total(out: &mut String, name: &str, value: &Total) {
    let _ = writeln!(
        out,
        "{name} {} · {} · {} contributions, {} suppressed, {} conflicts",
        number(value.value),
        if value.partial { "partial" } else { "reported" },
        value.contributors.len(),
        value.suppressed,
        value.conflicts
    );
}

pub fn audit(graph: &Graph, analysis: &Analysis, security: &Security) -> String {
    let mut out = String::from("AgentBase trace review · version 1\n");
    let _ = writeln!(
        out,
        "Trace {} · {} spans · {} relationships · {} review groups",
        short(&graph.id),
        graph.spans.len(),
        graph.relationships.len(),
        security.incidents.len()
    );
    out.push_str("Local evidence references are shortened to 16 characters. Times are relative milliseconds.\n");
    out.push_str("Imported assertions have no independent authentication. Reported grants and observed use are separate.\n");
    out.push_str("Review downstream work for possible impact. A link establishes neither cause nor compromise.\n");
    out.push_str("Inferred or unresolved links, messages and generic references are excluded from downstream paths.\n");
    let start = graph.spans.iter().filter_map(|s| s.start_ms).min();
    let relative = |t: Option<u64>| number(t.zip(start).and_then(|(t, base)| t.checked_sub(base)));
    let _ = writeln!(
        out,
        "\nTiming and usage\nElapsed {} · covered {} · summed work {} · {}",
        number(analysis.timing.elapsed_ms),
        number(analysis.timing.covered_ms),
        number(analysis.timing.summed_work_ms),
        if analysis.timing.partial {
            "partial"
        } else {
            "reported"
        }
    );
    if !analysis.timing.uncovered.is_empty() {
        out.push_str("No complete span covers the following intervals. Activity and clock alignment are unknown.\n");
    }
    for gap in &analysis.timing.uncovered {
        let _ = writeln!(
            out,
            "  {} to {} · after {} · before {}",
            relative(Some(gap.start_ms)),
            relative(Some(gap.end_ms)),
            short(&gap.after),
            short(&gap.before),
        );
    }
    total(&mut out, "Tokens", &analysis.charges.tokens);
    total(&mut out, "CPU ms", &analysis.charges.cpu_ms);
    total(
        &mut out,
        "USD millionths",
        &analysis.charges.cost_micros_usd,
    );
    let _ = writeln!(
        out,
        "Tool calls {} · {}",
        analysis.tools.total,
        if analysis.tools.partial {
            "partial"
        } else {
            "reported"
        }
    );
    out.push_str("\nDiagnostic patterns\n");
    out.push_str("Review these experimental matches against the source. The cause and live status remain unknown.\n");
    if graph.observed_through_ms.is_some() {
        let _ = writeln!(out, "Source cutoff {}", relative(graph.observed_through_ms));
    }
    if analysis.patterns.is_empty() {
        out.push_str("No patterns matched the submitted observations.\n");
    }
    for pattern in &analysis.patterns {
        let _ = write!(
            out,
            "{:?} · spans {}",
            pattern.kind,
            pattern
                .spans
                .iter()
                .map(short)
                .collect::<Vec<_>>()
                .join(", ")
        );
        if let Some(link) = &pattern.link {
            let _ = write!(out, " · link {}", short(link));
        }
        if let Some(ms) = pattern.duration_ms {
            let _ = write!(out, " · {ms} ms");
        }
        out.push('\n');
    }
    out.push_str("\nIncident review\n");
    if security.incidents.is_empty() {
        out.push_str(
            "No linked incidents identified. Coverage is limited to submitted evidence.\n",
        );
    }
    for incident in &security.incidents {
        let _ = writeln!(
            out,
            "{} · {:?} priority · {}",
            short(&incident.id),
            incident.severity,
            if incident.partial {
                "incomplete trace"
            } else {
                "observed trace"
            }
        );
        let _ = writeln!(
            out,
            "  Spans {}\n  Transfer links {}\n  External findings {}\n  Downstream spans {}\n  Path links {}",
            list(&incident.anchors),
            list(&incident.transfers),
            list(&incident.findings),
            list(&incident.downstream),
            list(&incident.paths)
        );
    }
    out.push_str("\nTransfers\n");
    for transfer in &security.transfers {
        let _ = writeln!(
            out,
            "{} · {} to {} · {:?}",
            short(&transfer.link),
            short(&transfer.parent),
            short(&transfer.child),
            transfer.risks
        );
        let _ = writeln!(
            out,
            "  Added {} · unexpected {} · added and used {} · use outside grant {}",
            grants(transfer.expanded.as_ref()),
            grants(transfer.unexpected.as_ref()),
            grants(transfer.exercised.as_ref()),
            grants(transfer.outside_grant.as_ref())
        );
    }
    out.push_str("\nExternal findings\n");
    for f in &graph.findings {
        let _ = writeln!(
            out,
            "{} · source {} · span {} · {:?} · {:?} · time {} · {}",
            short(&f.id),
            short(&f.source),
            short(&f.span),
            f.signal,
            f.severity,
            relative(f.at_ms),
            if security.unresolved_findings.contains(&f.id) {
                "span missing"
            } else {
                "matched by ID"
            }
        );
    }

    out.push_str("\nSpans\n");
    for span in &graph.spans {
        let _ = writeln!(
            out,
            "{} · {:?} {} · {:?} · {} to {} · {:?}",
            short(&span.id),
            span.format,
            short(&span.source_trace),
            span.role,
            relative(span.start_ms),
            relative(span.end_ms),
            span.outcome
        );
        let _ = writeln!(
            out,
            "  Task {} · attempt {} · grants {} · used {}",
            span.task.as_ref().map(short).unwrap_or("unknown"),
            number(span.attempt.map(u64::from)),
            grants(span.grants.as_ref()),
            grants(span.used.as_ref())
        );
        if let Some(runtime) = span.runtime {
            let _ = writeln!(out, "  Runtime {runtime:?}");
        }
        if let Some(stage) = span.stage {
            let _ = writeln!(out, "  Stage {stage:?}");
        }
        if let Some(tool) = span.tool {
            let _ = writeln!(
                out,
                "  Tool {tool:?} · call {} · operation {}",
                span.call.as_ref().map(short).unwrap_or("unknown"),
                span.operation.as_ref().map(short).unwrap_or("unknown")
            );
        }
        if span.last_progress_ms.is_some() || span.budget_ms.is_some() {
            let _ = writeln!(
                out,
                "  Last progress {} · budget {} ms",
                relative(span.last_progress_ms),
                number(span.budget_ms)
            );
        }
        if !span.gaps.is_empty() {
            let _ = writeln!(out, "  Coverage gaps {:?}", span.gaps);
        }
    }
    out.push_str("\nRelationships\n");
    for r in &graph.relationships {
        let e = &r.link;
        let _ = writeln!(
            out,
            "{} · {:?} {:?} · {:?} · {} to {}",
            short(&e.id),
            r.state,
            e.kind,
            e.basis,
            short(&e.from),
            e.to.as_ref().map(short).unwrap_or("unknown")
        );
        if let Some(carrier) = e.via.as_ref() {
            let _ = writeln!(out, "  Carrier {}", short(carrier));
        }
        if matches!(e.kind, LinkKind::Handoff | LinkKind::Delegation) {
            let _ = writeln!(
                out,
                "  Expected grants {}",
                grants(e.expected_grants.as_ref())
            );
        }
        if e.planned {
            out.push_str("  Planned retry\n");
        }
        if let Some(wait) = e.wait_ms {
            let _ = writeln!(out, "  Reported wait {wait} ms");
        }
        if let Some(reason) = r.reason {
            let _ = writeln!(out, "  Unresolved · {reason:?}");
        }
        if r.timing_mismatch {
            out.push_str("  Timing mismatch\n");
        }
    }
    out.push_str("\nEvidence gaps\n");
    for gap in &graph.gaps {
        let _ = writeln!(out, "{} · {:?}", short(&gap.span), gap.reason);
    }
    out.push_str("Missing instrumentation can conceal additional activity. Review original records before drawing conclusions.\n");
    out
}
