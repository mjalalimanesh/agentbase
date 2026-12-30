import { AlertTriangle, ArrowRight } from "lucide-react";
import type { Relationship } from "@/lib/traces";
import { Card } from "@/components/ui/card";
import { cn } from "@/lib/utils";
import { capabilities, Citation, duration, formats, human, numberText, OutcomeBadge, role, short, step, title, usd, type Navigation } from "@/components/traces/display";

const gaps: Record<string, string> = {
  unobservedHandoff: "The handoff has no recorded recipient.",
  unobservedMessage: "Message delivery is unobserved.",
  missingFindingSpan: "An external finding refers to an unavailable step.",
  missingSource: "The sender or parent is missing.",
  missingTarget: "The destination is unobserved.",
  missingCarrier: "The delivery step is missing.",
  inconsistentCarrier: "The delivery step and sender disagree.",
  ambiguousHandoff: "The sender, recipient or expected grants conflict for this handoff.",
  invalidRetry: "The retry lacks matching task and attempt evidence.",
  cycle: "The relationship would introduce a cycle.",
  timingMismatch: "Clocks or reported intervals disagree.",
  unzonedTime: "The timestamp lacks an offset.",
  missingParent: "The source omitted the parent field.",
  missingEnd: "No usable end time was reported.",
  missingStart: "No usable start time was reported.",
};

export function RelationshipRow({ nav, edge }: { nav: Navigation; edge: Relationship }) {
  const { link } = edge;
  return <div className="flex flex-wrap gap-x-3 gap-y-1.5 items-center text-xs leading-relaxed py-2">
    <span className="font-medium min-w-20">{human(link.kind)}{link.planned && " · planned"}</span>
    <Citation nav={nav} id={link.from} /><ArrowRight size={13} className="text-ink-muted" /><Citation nav={nav} id={link.to} />
    {link.via && <span className="text-ink-muted">via <Citation nav={nav} id={link.via} /></span>}
    {link.waitMs != null && <span>Wait {duration(link.waitMs)}</span>}
    {edge.timingMismatch && <span className="text-warning">Timing mismatch</span>}
    {edge.reason === "ambiguousHandoff" && <span>Expected grants · {capabilities(link.expectedGrants)}</span>}
    {edge.reason && <span className="text-warning">{gaps[edge.reason] ?? human(edge.reason)}</span>}
    <span className="text-ink-muted sm:ml-auto">{human(link.basis)} · {short(link.id)}</span>
  </div>;
}

export function Coverage({ nav }: { nav: Navigation }) {
  const { graph } = nav.report;
  const missing = graph.relationships.filter(r => r.state === "unresolved" || r.timingMismatch);
  const partial = graph.spans.filter(s => s.gaps.length);
  if (!(missing.length + partial.length + graph.gaps.length)) return null;
  return <details className="text-sm rounded-xl bg-warning/5 border border-warning/30 px-4 py-3">
    <summary className="cursor-pointer flex flex-wrap gap-2 items-center font-medium">
      <AlertTriangle size={15} className="text-warning" /> Evidence gaps
      <span className="text-ink-muted font-normal text-xs">{graph.gaps[0] ? gaps[graph.gaps[0].reason] ?? human(graph.gaps[0].reason) : "Review missing fields and timing."}</span>
    </summary>
    <div className="divide-y divide-line mt-2 text-xs">
      {graph.gaps.map(({ span, reason }, i) => <p key={i} className="py-2">
        <Citation nav={nav} id={span} /> · {gaps[reason] ?? human(reason)}
      </p>)}
      {partial.map(s => <p key={s.id} className="py-2">
        <Citation nav={nav} id={s.id} /> · {s.gaps.map(g => gaps[g] ?? human(g)).join(" · ")}
      </p>)}
      {missing.map(edge => <RelationshipRow key={edge.link.id} edge={edge} nav={nav} />)}
    </div>
  </details>;
}

export function Evidence({ nav }: { nav: Navigation }) {
  const { report: { graph, analysis }, selected: s } = nav;
  if (!s) return <Card className="text-sm text-ink-muted">No spans have been linked to this trace yet.</Card>;
  const index = nav.order.get(s.id)!;
  const time = analysis.timing.spans[index];
  const links = graph.relationships.filter(({ link }) => [link.from, link.to, link.via].includes(s.id));
  const warnings = graph.gaps.filter(g => g.span === s.id).map(g => g.reason).concat(s.gaps);
  return (
    <Card role="region" aria-label="Step evidence" className="space-y-4">
      <div className="flex items-center flex-wrap gap-2">
        <span className="text-xs font-mono text-ink-muted">{step(index)}</span>
        <h3 className="font-semibold text-sm">{title(s)}{role(s) !== title(s) && " · " + role(s)}</h3>
        <OutcomeBadge outcome={s.outcome} />
        {s.runtime && <span className="text-xs text-ink-muted">Reported runtime · {s.runtime}</span>}
        <span className="text-xs text-ink-muted sm:ml-auto">{formats[s.format]} · {short(s.sourceTrace)} · Span {short(s.id)}</span>
      </div>
      {warnings.length > 0 && <p className="text-sm flex gap-2 items-center"><AlertTriangle size={15} className="text-warning shrink-0" />
        {warnings.map(w => gaps[w] ?? human(w)).join(" ")}</p>}
      <dl className="grid grid-cols-2 md:grid-cols-4 gap-4 text-xs">
        {[
          ["Task", s.task ? short(s.task) : "Unknown"], ["Attempt", numberText(s.attempt)],
          ["Duration", duration(time.durationMs)], ["Own interval", time.repeatedCall ? "Duplicate call" : duration(time.selfMs)],
          ["Granted", capabilities(s.grants)], ["Reported use", capabilities(s.used)],
          ["Tool call", s.call ? short(s.call) : "Unknown"],
          ["Started", s.startMs == null ? "Unknown" : new Date(s.startMs).toISOString().replace("T", " ")],
        ].map(([label, value]) => <div key={label} className="space-y-1"><dt className="text-ink-muted">{label}</dt><dd className="leading-relaxed">{value}</dd></div>)}
      </dl>
      {s.operation && <p className="text-xs text-ink-muted">Reported operation {short(s.operation)}</p>}
      {(s.lastProgressMs != null || s.budgetMs != null) && <p className="text-xs leading-relaxed text-ink-muted">
        Last progress {s.lastProgressMs == null ? "unknown" : new Date(s.lastProgressMs).toISOString()} · Inactivity budget {duration(s.budgetMs)} ·
        Source cutoff {graph.observedThroughMs == null ? "unknown" : new Date(graph.observedThroughMs).toISOString()}
      </p>}
      {s.measurements.map(m => <p key={m.id} className="text-xs text-ink-muted">
        {human(m.scope)} report {short(m.id)} · Tokens {numberText(m.values.tokens)} · CPU {duration(m.values.cpuMs)} · Cost {usd(m.values.costMicrosUsd)}
      </p>)}
      {(["recorded", "inferred", "unresolved"] as const).map(state => {
        const rows = links.filter(r => r.state === state);
        if (!rows.length) return null;
        return <div key={state}>
          <h4 className={cn("text-xs font-medium", state === "recorded" ? "text-ink-muted" : "text-warning")}>
            {human(state)} links · {rows.length}
          </h4>
          <div className="divide-y divide-line">{rows.map(edge => <RelationshipRow key={edge.link.id} edge={edge} nav={nav} />)}</div>
        </div>;
      })}
      {!links.length && <p className="text-xs text-ink-muted">No linked steps in the submitted evidence.</p>}
    </Card>
  );
}
