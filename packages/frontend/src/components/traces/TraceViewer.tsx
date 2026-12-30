import { useMemo, useRef, useState } from "react";
import { Activity, ChartGantt, Download, FileText, Network, ShieldCheck } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import type { Report } from "@/lib/traces";
import { cn } from "@/lib/utils";
import { plural, type Navigation } from "@/components/traces/display";
import { Diagnostics, Totals } from "@/components/traces/Diagnostics";
import { Coverage, Evidence, RelationshipRow } from "@/components/traces/Evidence";
import { allSteps, filterSteps, indexSteps, type Selection } from "@/components/traces/navigation";
import { TraceFilter } from "@/components/traces/TraceFilter";
import { TraceMap } from "@/components/traces/TraceMap";
import { TraceTimeline } from "@/components/traces/TraceTimeline";
import { TraceSecurity } from "@/components/traces/TraceSecurity";

function download(report: Report) {
  const blob = new Blob([report.audit], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "agentbase-trace-" + report.graph.id.slice(0, 10) + ".txt";
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const views = [
  ["Map", Network], ["Timeline", ChartGantt], ["Diagnostics", Activity], ["Security", ShieldCheck], ["Audit", FileText],
] as const;
type View = typeof views[number][0];

export function TraceViewer({ report }: { report: Report }) {
  const { graph, analysis, security } = report;
  const [view, setView] = useState<View>("Map");
  const [id, setId] = useState(() => graph.spans.find(s => s.outcome === "failed")?.id ?? graph.spans[0]?.id);
  const order = useMemo(() => new Map(graph.spans.map((s, i) => [s.id, i])), [graph]);
  const [selection, setSelection] = useState<Selection>(allSteps);
  const index = useMemo(() => indexSteps(graph), [graph]);
  const displayed = useMemo(() => filterSteps(graph, selection, index), [graph, selection, index]);
  const selected = displayed.spans.find(s => s.id === id) ?? displayed.spans[0];
  const change = (value: Selection) => {
    if (selected) setId(selected.id);
    setSelection(value);
  };
  const bar = useRef<HTMLElement>(null);
  const inspect = (id: string) => {
    if (!displayed.spans.some(s => s.id === id)) setSelection(allSteps);
    setId(id);
    if (view !== "Timeline") setView("Map");
    requestAnimationFrame(() => bar.current?.scrollIntoView({ block: "start" }));
  };
  const nav: Navigation = { report, displayed, gapSteps: index.gaps, selected, order, inspect, pick: setId };
  const proposals = graph.relationships.filter(r => r.state === "inferred");
  const active = view === "Map" || view === "Timeline";
  return <>
    <Totals analysis={analysis} />
    <nav ref={bar} aria-label="Trace views" className="flex items-center flex-wrap gap-x-1 gap-y-2 scroll-mt-4">
      {views.map(([label, Icon]) => <button key={label} type="button" aria-pressed={view === label}
        onClick={() => setView(label)}
        className={cn("cursor-pointer flex items-center gap-2 px-3 py-2 rounded-lg text-sm font-medium",
          view === label ? "bg-ink text-surface" : "text-ink-muted hover:bg-raised hover:text-ink")}>
        <Icon size={15} />{label}
        {label === "Security" && !!security.incidents.length && <span aria-hidden="true">· {security.incidents.length}</span>}
        {label === "Diagnostics" && !!analysis.patterns.length && <span aria-hidden="true">· {analysis.patterns.length}</span>}
      </button>)}
      <p className="ml-auto text-xs text-ink-muted">{plural(graph.spans.length, "span")} · {plural(graph.relationships.length, "link")}</p>
    </nav>
    {view !== "Audit" && <Coverage nav={nav} />}
    {active && <>
      {graph.spans.length > 0 && <TraceFilter nav={nav} selection={selection} change={change} />}
      {displayed.spans.length > 0 && (view === "Map" ? <TraceMap nav={nav} /> : <TraceTimeline nav={nav} />)}
      {!selected && graph.spans.length > 0
        ? <Card className="text-sm text-ink-muted">No matching steps. Try a step number or a shortened ID from the audit.</Card>
        : <Evidence nav={nav} />}
      {proposals.length > 0 && <details className="text-sm bg-surface border border-line rounded-xl px-4 py-3">
        <summary className="cursor-pointer font-medium">Inferred links · {proposals.length}</summary>
        <p className="text-xs text-ink-muted mt-3">Suggested by the source. These links are excluded from timing and incident paths.</p>
        {proposals.map(r => <RelationshipRow key={r.link.id} nav={nav} edge={r} />)}
      </details>}
    </>}
    {view === "Diagnostics" && <Diagnostics nav={nav} />}
    {view === "Security" && <TraceSecurity nav={nav} />}
    {view === "Audit" && <Card className="space-y-3">
      <div className="flex gap-2 flex-wrap justify-between items-center">
        <h3 className="font-semibold text-sm">Redacted trace review</h3>
        <Button size="sm" variant="secondary" onClick={() => download(report)}><Download size={14} />Download audit</Button>
      </div>
      <p className="text-sm text-ink-muted">Check the relative timing, shortened IDs and incident details before sharing. Local deletion cannot remove exported copies.</p>
      <pre className="bg-base rounded-lg p-3 text-xs leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere] max-h-[32rem] overflow-y-auto" tabIndex={0}>{report.audit}</pre>
    </Card>}
  </>;
}
