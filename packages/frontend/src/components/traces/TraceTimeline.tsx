import { useEffect, useRef } from "react";
import { cn } from "@/lib/utils";
import { duration, formats, human, role, step, title, type Navigation } from "@/components/traces/display";

const grid = "grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_54px] sm:grid-cols-[210px_1fr_90px] gap-2 items-center px-3";

export function TraceTimeline({ nav }: { nav: Navigation }) {
  const { graph, analysis: { timing } } = nav.report;
  const panel = useRef<HTMLDivElement>(null);
  const focus = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const el = focus.current, container = panel.current;
    if (!el || !container) return;
    if (el.offsetTop < container.scrollTop || el.offsetTop + el.offsetHeight > container.scrollTop + container.clientHeight) {
      container.scrollTop = el.offsetTop - container.clientHeight / 2;
    }
  }, [nav.selected]);
  const scale = timing.elapsedMs ?? 0;
  return (
    <section className="rounded-xl overflow-hidden border border-line bg-surface" aria-label="Trace timeline">
      <header className={cn(grid, "py-3 text-xs font-medium text-ink-muted bg-raised/50 border-b border-line")}>
        <span>Step</span>
        {scale > 0 ? <div className="flex justify-between tabular-nums">
          <span>0</span>
          <span className="hidden sm:block">{duration(scale / 2)}</span>
          <span>{duration(scale)}</span>
        </div> : <span>Interval</span>}
        <span className="text-right">Time</span>
      </header>
      <div ref={panel} className="max-h-[30rem] overflow-auto divide-y divide-line relative">
        {graph.spans.map((s, i) => {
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
