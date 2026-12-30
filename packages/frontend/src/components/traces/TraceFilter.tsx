import { ChevronLeft, ChevronRight, Search, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { step, type Navigation } from "@/components/traces/display";
import { allSteps, type Scope, type Selection } from "@/components/traces/navigation";

export function TraceFilter({ nav, selection, change }: {
  nav: Navigation;
  selection: Selection;
  change: (value: Selection) => void;
}) {
  const { scope, query, anchor } = selection;
  const { displayed: { spans }, selected, order } = nav;
  const position = spans.findIndex(s => s.id === selected?.id);
  const focused = scope === "task" || scope === "upstream" || scope === "downstream";
  const filtering = focused || scope !== "all" || !!query;
  const move = (offset: number) => {
    if (spans.length) nav.pick(spans[(position + offset + spans.length) % spans.length].id);
  };
  const start = (next: Scope) => {
    const anchored = next === "task" || next === "upstream" || next === "downstream";
    change({ scope: next, query: anchored ? "" : query, anchor: anchored ? selected?.id : undefined });
  };
  return (
    <section aria-label="Find trace steps" className="space-y-2">
      <div className="flex items-center flex-wrap gap-2">
        <div className="relative grow min-w-36">
          <Search size={15} className="text-ink-muted absolute left-3 top-2.5 pointer-events-none" />
          <Input type="search" className="bg-surface pl-9 text-xs" placeholder="Find step, source or ID"
            aria-label="Find trace step" value={query} maxLength={128} spellCheck={false} autoComplete="off"
            onChange={e => change({ ...selection, query: e.target.value })}
            onKeyDown={e => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Enter") { e.preventDefault(); move(e.shiftKey ? -1 : 1); }
              if (e.key === "Escape") { e.preventDefault(); change(allSteps); }
            }} />
        </div>
        <select aria-label="Step filter" value={scope} onChange={e => start(e.target.value as Scope)}
          className="bg-surface border border-line rounded-lg px-2 h-9 text-xs cursor-pointer">
          <option value="all">All steps</option>
          <option value="failure">Failures</option>
          <option value="open">Open steps</option>
          <option value="gap">Evidence gaps</option>
          <option value="transfer">Transfers</option>
          <optgroup label="From selected step">
            <option value="task" disabled={!selected?.task}>Same task</option>
            <option value="upstream" disabled={!selected}>Upstream</option>
            <option value="downstream" disabled={!selected}>Downstream</option>
          </optgroup>
        </select>
        <div className="flex items-center gap-1 ml-auto">
          <Button size="sm" variant="ghost" className="px-2" onClick={() => move(-1)}
            disabled={spans.length < 2} aria-label="Previous matching step"><ChevronLeft size={15} /></Button>
          <span className="text-xs tabular-nums text-ink-muted" role="status">
            {spans.length ? (position + 1) + " of " + spans.length : "No matches"}
          </span>
          <Button size="sm" variant="ghost" className="px-2" onClick={() => move(1)}
            disabled={spans.length < 2} aria-label="Next matching step"><ChevronRight size={15} /></Button>
          {filtering && <Button size="sm" variant="secondary" onClick={() => change(allSteps)}>
            <X size={13} />Clear filters
          </Button>}
        </div>
      </div>
      {filtering && <p className="text-xs text-ink-muted leading-relaxed">
        {anchor && <span className="text-ink font-medium">
          {scope === "task" ? "Task at" : scope === "upstream" ? "Upstream of" : "Downstream of"} step {step(order.get(anchor)!)}.{" "}
        </span>}
        {anchor && scope !== "task" && "Includes the selected origin, recorded work paths and their carriers. "}
        Step numbers, timing, totals and evidence use the full trace.
      </p>}
    </section>
  );
}
