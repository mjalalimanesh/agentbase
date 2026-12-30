import { useEffect, useId, useMemo, useRef, useState } from "react";
import { AlertTriangle, Minus, Plus, Scan } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { formats, human, icons, role, step, title, type Navigation } from "@/components/traces/display";
import { connection, layout, nodeHeight, nodeWidth, pathBetween } from "@/components/traces/layout";

export function TraceMap({ nav }: { nav: Navigation }) {
  const { graph } = nav.report;
  const diagram = useMemo(() => layout(graph), [graph]);
  const frame = useRef<HTMLDivElement>(null);
  const marker = useId();
  const [width, setWidth] = useState(0);
  const [zoom, setZoom] = useState<number>();
  const [inferred, setInferred] = useState(false);
  const hasProposals = graph.relationships.some(r => r.state === "inferred");
  const scale = zoom ?? Math.max(.86, Math.min(1, width / diagram.width));
  const point = nav.selected && diagram.points.get(nav.selected.id);
  useEffect(() => {
    const el = frame.current;
    if (!el) return;
    const update = () => setWidth(el.clientWidth);
    const observer = new ResizeObserver(update);
    observer.observe(el);
    update();
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    const el = frame.current;
    if (!el || !point || !width) return;
    const { x, y } = point;
    if (x * scale < el.scrollLeft || (x + nodeWidth + 12) * scale > el.scrollLeft + width) {
      el.scrollLeft = (x + nodeWidth / 2) * scale - width / 2;
    }
    if (y * scale < el.scrollTop || (y + nodeHeight + 12) * scale > el.scrollTop + el.clientHeight) {
      el.scrollTop = (y + nodeHeight / 2) * scale - el.clientHeight / 2;
    }
  }, [width, scale, point]);
  const visible = graph.relationships.filter(r => r.state === "recorded" || (r.state === "inferred" && inferred));
  const active = (id: string) => id === nav.selected?.id;
  const related = new Set<string | null>();
  for (const r of visible) {
    const ids = [r.link.from, r.link.to, r.link.via];
    if (ids.includes(nav.selected?.id ?? "")) ids.forEach(id => related.add(id));
  }
  const gaps = new Set(graph.gaps.map(g => g.span));
  for (const r of graph.relationships) {
    if (r.state !== "unresolved" && !r.timingMismatch) continue;
    gaps.add(r.link.from);
    if (r.link.to) gaps.add(r.link.to);
  }
  return (
    <section aria-label="Relationship map" className="rounded-xl border border-line bg-surface overflow-hidden">
      <header className="px-4 py-2 border-b border-line flex flex-wrap gap-3 items-center text-xs text-ink-muted">
        <span className="inline-flex items-center gap-2"><span className="h-0.5 w-5 bg-ink-dim" />Recorded</span>
        {hasProposals && <label className="flex gap-2 items-center cursor-pointer">
          <input type="checkbox" className="accent-accent" checked={inferred} onChange={e => setInferred(e.target.checked)} />
          <span className="w-4 border-t-2 border-dashed border-warning" />Show inferred
        </label>}
        <div className="ml-auto flex gap-1 items-center">
          <Button size="sm" variant="ghost" className="px-2" aria-label="Zoom out" disabled={scale <= .5} onClick={() => setZoom(Math.max(.5, scale - .15))}><Minus size={14} /></Button>
          <span className="tabular-nums w-10 text-center">{Math.round(scale * 100)}%</span>
          <Button size="sm" variant="ghost" className="px-2" aria-label="Zoom in" disabled={scale >= 1.5} onClick={() => setZoom(Math.min(1.5, scale + .15))}><Plus size={14} /></Button>
          <Button size="sm" variant="ghost" className="px-2" aria-label="Reset zoom" onClick={() => setZoom(undefined)}><Scan size={15} /></Button>
        </div>
      </header>

<div ref={frame} className="max-h-[30rem] overflow-auto bg-base" tabIndex={0} aria-label="Scrollable workflow graph"
        style={{ backgroundImage: "radial-gradient(var(--line) 1px, transparent 1px)", backgroundSize: "17px 17px" }}>
        <div className="relative mx-auto overflow-hidden" style={{ width: Math.floor(diagram.width * scale), height: Math.ceil(diagram.height * scale) }}>
          <div className="relative origin-top-left" style={{ width: diagram.width, height: diagram.height, transform: "scale(" + scale + ")" }}>
            <svg className="absolute inset-0" width={diagram.width} height={diagram.height} aria-hidden="true">
              <defs>
                {["accent", "ink-dim", "warning"].map(tone =>
                  <marker id={marker + tone} key={tone} viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto">
                    <path d="M0 0L10 5L0 10Z" fill={"var(--" + tone + ")"} />
                  </marker>)}
              </defs>
              {visible.map(r => {
                const { from, to } = connection(r);
                const a = diagram.points.get(from);
                const b = to && diagram.points.get(to);
                if (!a || !b) return null;
                const important = active(from) || active(r.link.from) || active(to);
                const proposed = r.state === "inferred";
                const tone = proposed ? "warning" : important ? "accent" : "ink-dim";
                return <path key={r.link.id} d={pathBetween(a, b, proposed)} stroke={"var(--" + tone + ")"} fill="none"
                  strokeWidth={important ? 2 : 1.6} strokeDasharray={proposed ? "5 4" : undefined}
                  opacity={important || proposed ? 1 : .62} markerEnd={"url(#" + marker + tone + ")"} />;
              })}
            </svg>
            {graph.spans.map((s, i) => {
              const pos = diagram.points.get(s.id)!;
              const Icon = icons[s.role];
              const failed = s.outcome === "failed";
              const gap = gaps.has(s.id) || !!s.gaps.length;
              return <button type="button" key={s.id} aria-pressed={active(s.id)}
                aria-label={"Step " + step(i) + " " + title(s) + " " + role(s) + ", " + human(s.outcome) + (gap ? ", gap" : "")}
                style={{ left: pos.x, top: pos.y, width: nodeWidth, height: nodeHeight }}
                className={cn("absolute rounded-lg px-3 border bg-surface text-left shadow-sm cursor-pointer hover:border-accent transition-colors",
                  active(s.id) ? "border-accent ring-2 ring-accent/20" : related.has(s.id) ? "border-line-strong" : "border-line")}
                onClick={() => nav.pick(s.id)}>
                <span className="flex items-center gap-1.5 text-xs font-semibold">
                  <span className="text-[10px] font-mono text-ink-muted">{step(i)}</span>
                  <span className="truncate">{title(s)}</span>
                  {gap && <AlertTriangle size={13} className="text-warning ml-auto shrink-0" />}
                </span>
                <span className="text-[11px] mt-2 text-ink-muted flex items-center gap-1.5">
                  <Icon size={13} className="shrink-0" />
                  <span className={cn("truncate", failed && "text-danger font-semibold")}>
                    {failed ? role(s) + " failed" : formats[s.format]}
                  </span>
                  {s.attempt != null && s.attempt > 1 && <span className="ml-auto font-mono">×{s.attempt}</span>}
                </span>
              </button>;
            })}
          </div>
        </div>
      </div>
    </section>
  );
}
