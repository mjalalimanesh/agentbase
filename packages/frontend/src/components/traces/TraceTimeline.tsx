import { useEffect, useRef } from "react";
import { cn } from "@/lib/utils";
import { Citation, duration, formats, human, plural, role, step, title, type Navigation } from "@/components/traces/display";

const grid = "grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_54px] sm:grid-cols-[210px_1fr_90px] gap-2 items-center px-3";

function UncoveredIntervals({ nav }: { nav: Navigation }) {
  const { uncovered, startMs, elapsedMs, coveredMs } = nav.report.analysis.timing;
  if (!uncovered.length || startMs == null || !elapsedMs || coveredMs == null) return null;
  return (
    <details aria-label="Uncovered intervals" className="border-b border-line text-xs">
      <summary className="cursor-pointer py-3 px-3 font-medium">
        {duration(elapsedMs - coveredMs)} uncovered · {plural(uncovered.length, "interval")} between complete spans
      </summary>
      <p className="text-ink-muted px-3 pb-2 leading-relaxed">Offsets start at the first complete span.
        Open or missing steps and differences between clocks can leave gaps. These intervals do not establish a delay.</p>
      <div className="max-h-44 overflow-auto px-3 divide-y divide-line">
        {uncovered.map(gap => <div key={gap.startMs} className="flex flex-wrap gap-x-3 gap-y-1 py-2">
          <span className="font-medium tabular-nums">{duration(gap.endMs - gap.startMs)}</span>
          <span className="text-ink-muted tabular-nums">+{duration(gap.startMs - startMs)} to +{duration(gap.endMs - startMs)}</span>
          <span>After <Citation nav={nav} id={gap.after} /></span>
          <span>Before <Citation nav={nav} id={gap.before} /></span>
        </div>)}
      </div>
    </details>
  );
}

export function TraceTimeline({ nav }: { nav: Navigation }) {
  const { displayed: graph, report: { analysis: { timing } } } = nav;
  const panel = useRef<HTMLDivElement>(null);
  const focus = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const el = focus.current, container = panel.current;
    if (!el || !container) return;
    if (el.offsetTop < container.scrollTop || el.offsetTop + el.offsetHeight > container.scrollTop + container.clientHeight) {
      container.scrollTop = el.offsetTop - container.clientHeight / 2;
    }
  }, [nav.selected, graph]);
  const scale = timing.elapsedMs ?? 0;
  return (
    <section className="rounded-xl overflow-hidden border border-line bg-surface" aria-label="Trace timeline">
      <UncoveredIntervals nav={nav} />
      <header className={cn(grid, "py-3 text-xs font-medium text-ink-muted bg-raised/50 border-b border-line")}>
        <span>Step</span>
        {scale > 0 ? <div className="flex justify-between tabular-nums">
          <span>0</span>
          <span className="hidden sm:block">{duration(scale / 2)}</span>
          <span>{duration(scale)}</span>
        </div> : <span>Interval</span>}
        <span className="text-right">Time</span>
        {!!timing.uncovered.length && scale > 0 && timing.startMs != null && <div aria-hidden="true"
          className="col-start-2 relative h-1.5 bg-ink-muted rounded overflow-hidden">
          {timing.uncovered.map(gap => <span key={gap.startMs} className="absolute h-full bg-surface"
            style={{ left: (gap.startMs - timing.startMs!) / scale * 100 + "%", width: (gap.endMs - gap.startMs) / scale * 100 + "%" }} />)}
        </div>}
      </header>
      <div ref={panel} className="max-h-[30rem] overflow-auto divide-y divide-line relative">
        {graph.spans.map(s => {
          const i = nav.order.get(s.id)!;
          const selected = s.id === nav.selected?.id;
          const ms = timing.spans[i].durationMs;
          const positioned = scale && ms != null && s.startMs != null && timing.startMs != null;
          const left = positioned ? (s.startMs! - timing.startMs!) / scale * 100 : 0;
          const span = positioned ? ms! / scale * 100 : 0;
          return (
            <button key={s.id} aria-pressed={selected} ref={selected ? focus : null}
              aria-label={"Step " + step(i) + " " + title(s) + ", " + human(s.outcome) + ", " + duration(ms)}
              className={cn(grid, "py-2 text-left cursor-pointer w-full hover:bg-raised focus-visible:outline-offset-[-2px]",
                selected && "bg-accent/5 shadow-[inset_3px_0_var(--accent)]")}
              onClick={() => nav.pick(s.id)}>
              <span className="flex gap-2 items-start">
                <span className="text-[10px] text-ink-muted font-mono pt-0.5 hidden sm:inline">{step(i)}</span>
                <span className="min-w-0">
                  <span className="block font-medium truncate text-xs">{title(s)}{(s.attempt ?? 0) > 1 ? " · " + s.attempt : ""}</span>
                  <span className={cn("block truncate text-[11px] mt-1", s.outcome === "failed" ? "text-danger font-medium" : "text-ink-muted")}>
                    {s.outcome === "failed" ? role(s) + " failed" : formats[s.format]}
                  </span>
                </span>
              </span>
              <span aria-hidden="true" className="flex items-center h-9 relative border-x border-line">
                {[25, 50, 75].map(position => <span key={position} style={{ left: position + "%" }} className="absolute h-full border-l border-line" />)}
                {positioned ? <span className={cn("absolute h-3 rounded-sm",
                  s.outcome === "failed" ? "bg-danger" : selected ? "bg-accent" :
                    s.outcome === "unknown" ? "bg-warning" : s.role === "workflow" || s.role === "agent" ? "bg-ink-muted" : "bg-ink-dim/70")}
                  style={{ left: "min(" + left + "%, calc(100% - 3px))", width: "max(" + span + "%, 3px)" }} />
                  : <span className="relative px-2 text-xs text-ink-muted">No scale</span>}
              </span>
              <span className="text-right text-xs tabular-nums">{duration(ms)}</span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
