import { Timer } from "lucide-react";
import { Card } from "@/components/ui/card";
import type { Analysis, Pattern, Total } from "@/lib/traces";
import { Citations, duration, human, numberText, plural, short, usd, type Navigation } from "@/components/traces/display";

export function Totals({ analysis: a }: { analysis: Analysis }) {
  const { timing: t, charges: c } = a;
  const items: [string, string, boolean][] = [
    ["Elapsed", duration(t.elapsedMs), t.partial],
    ["Summed work", duration(t.summedWorkMs), t.partial],
    ["Tool calls", numberText(a.tools.total), a.tools.partial],
    ["Tokens", numberText(c.tokens.value), c.tokens.partial],
    ["CPU", duration(c.cpuMs.value), c.cpuMs.partial],
    ["Cost in USD", usd(c.costMicrosUsd.value), c.costMicrosUsd.partial],
  ];
  return <dl className="rounded-xl border border-line grid grid-cols-2 sm:grid-cols-3 xl:grid-cols-6 gap-x-4 gap-y-3 p-4 bg-surface">
    {items.map(([label, value, partial]) => <div key={label} className="space-y-1">
      <dt className="text-xs text-ink-muted">{label}</dt>
      <dd className="flex gap-x-2 items-baseline flex-wrap">
        <span className="font-semibold tabular-nums tracking-tight [overflow-wrap:anywhere]">{value}</span>
        {partial && value !== "Unknown" && <span className="text-[11px] text-ink-muted">Partial</span>}
      </dd>
    </div>)}
  </dl>;
}

const patterns: Record<Pattern["kind"], [string, string]> = {
  possibleStall: ["Possible stall", "The source cutoff exceeds the reported progress budget. Check for missing instrumentation or an expected wait."],
  repeatedFailure: ["Repeated failures", "At least two attempts at one task reported failure. Review the first failure and the conditions of the retry."],
  repeatedTool: ["Repeated tool calls", "Three or more successful calls share an operation key in one attempt. Confirm whether each call needed fresh results."],
  dependencyWait: ["Coordination delay", "The measured wait took at least one second and 10% of the elapsed interval. Check the prerequisite and its recipient."],
};

export function Diagnostics({ nav }: { nav: Navigation }) {
  const { timing, tools, charges: c, patterns: results } = nav.report.analysis;
  const measures: [string, Total, string][] = [
    ["Tokens", c.tokens, numberText(c.tokens.value)],
    ["CPU", c.cpuMs, duration(c.cpuMs.value)],
    ["Cost in USD", c.costMicrosUsd, usd(c.costMicrosUsd.value)],
  ];
  return <div className="grid lg:grid-cols-2 gap-4 items-start">
    <Card className="space-y-4">
      <h3 className="font-semibold text-sm">Performance observations</h3>
      {results.length ? results.map((pattern, i) => <div key={i} className="space-y-2 text-sm border-t border-line pt-4">
        <div className="flex items-center gap-2 font-medium flex-wrap">
          <Timer size={15} />{patterns[pattern.kind][0]}
          {pattern.durationMs != null && <span className="text-ink-muted">{duration(pattern.durationMs)}</span>}
        </div>
        <p className="text-ink-muted">{patterns[pattern.kind][1]}</p>
        <div className="text-xs space-y-2">
          <Citations nav={nav} ids={pattern.spans} />
          {pattern.link && <p className="text-ink-muted">Link {short(pattern.link)}</p>}
        </div>
      </div>) : <p className="text-sm text-ink-muted">No patterns matched. Unknown work and missing measurements can hide a delay.</p>}
      <p className="text-xs text-ink-muted">Experimental signals. Planned retries are excluded. An old import cannot establish a live stall.</p>
    </Card>
    <Card className="space-y-4 text-sm">
      <h3 className="font-semibold">How totals were calculated</h3>
      <p className="text-ink-muted">Observed intervals cover {duration(timing.coveredMs)}. Summed work excludes nested time but counts parallel branches independently. It can include waits.</p>
      <p>{Object.entries(tools.byTool).map(([type, n]) => human(type) + " " + n).join(" · ") || "No tool calls observed"}</p>
      {!!tools.repeatedIds && <p className="text-ink-muted">{plural(tools.repeatedIds, "duplicate call ID")} excluded.</p>}
      {measures.map(([name, total, text]) => (
        <div key={name} className="border-t pt-3 border-line space-y-2">
          <div className="font-medium">{name} · {text}{total.partial && " · Partial"}</div>
          <p className="text-xs text-ink-muted">{total.suppressed} nested, repeated or excluded reports · {plural(total.conflicts, "conflict")}</p>
          <div className="text-xs"><Citations nav={nav} ids={total.contributors} /></div>
        </div>
      ))}
      <p className="text-xs text-ink-muted">Contributors use reported measurements. Missing data is unknown. Inclusive totals cover nested spans. Repeated billing IDs count once.</p>
    </Card>
  </div>;
}
