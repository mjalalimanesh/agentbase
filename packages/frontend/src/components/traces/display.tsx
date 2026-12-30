import { ArrowRightLeft, Bot, CheckCheck, CircleDashed, MessageSquareText, Network, Sparkles, Wrench } from "lucide-react";
import type { Format, Graph, Measured, Outcome, Report, Role, Span } from "@/lib/traces";
import { Badge } from "@/components/ui/badge";

export const formats: Record<Format, string> = {
  agentbase: "AgentBase", agentsSdk: "Agents SDK", langSmith: "LangSmith", otlp: "OpenTelemetry",
};
export const icons: Record<Role, typeof Bot> = {
  agent: Bot, workflow: Network, tool: Wrench, handoff: ArrowRightLeft,
  model: Sparkles, message: MessageSquareText, check: CheckCheck, other: CircleDashed,
};
export const short = (id: string) => "#" + id.slice(0, 9);
export const human = (value: string) => value.replace(/([a-z])([A-Z])/g, (_, a, b) => a + " " + b.toLowerCase())
  .replace(/^./, c => c.toUpperCase());
export const capabilities = (set: string[] | null) => set ? set.map(human).join(", ") || "None reported" : "Unknown";
export const title = (s: Span) => human(s.stage ?? s.tool ?? s.role);
export const role = (s: Span) => human(s.tool ?? s.role);
export const duration = (n: Measured) => n === null ? "Unknown" : n < 1000 ? n + " ms"
  : n < 60000 ? +(n / 1000).toFixed(3) + " s" : Math.floor(n / 60000) + "m " + +(n % 60000 / 1000).toFixed(1) + "s";
export const usd = (n: Measured) => n == null ? "Unknown" :
  (n / 1e6).toLocaleString("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 6 });
export const numberText = (n: Measured) => n == null ? "Unknown" : n.toLocaleString();
export const plural = (n: number, word: string) => n.toLocaleString() + " " + word + (n === 1 ? "" : "s");
export const countGaps = (graph: Graph) => graph.gaps.length + graph.spans.reduce((n, s) => n + s.gaps.length, 0)
  + graph.relationships.filter(r => r.state === "unresolved" || r.timingMismatch).length;
export function OutcomeBadge({ outcome }: { outcome: Outcome }) {
  const variant = outcome === "failed" ? "danger" : outcome === "succeeded" ? "success"
    : outcome === "open" ? "accent" : outcome === "finished" ? "default" : "warning";
  return <Badge variant={variant}>{human(outcome)}</Badge>;
}

export interface Navigation {
  report: Report;
  displayed: Pick<Graph, "spans" | "relationships">;
  gapSteps: Set<string>;
  selected?: Span;
  order: Map<string, number>;
  pick: (id: string) => void;
  inspect: (id: string) => void;
}
export const step = (n: number) => String(n + 1).padStart(2, "0");

export function Citation({ nav, id, label }: { nav: Navigation; id: string | null; label?: string }) {
  if (!id) return <span className="text-warning">Unknown destination</span>;
  const index = nav.order.get(id);
  if (index == null) return <span className="text-warning">Missing step {short(id)}</span>;
  return <button type="button" className="text-left cursor-pointer text-ink font-medium underline decoration-ink-dim/70 hover:decoration-accent underline-offset-4"
    onClick={() => nav.inspect(id)}>{label ?? step(index) + " " + title(nav.report.graph.spans[index])}</button>;
}

export function Citations({ nav, ids }: { nav: Navigation; ids: string[] }) {
  if (!ids.length) return <>None recorded</>;
  return <span className="inline-flex flex-wrap gap-x-3 gap-y-1">
    {ids.map(id => <Citation key={id} nav={nav} id={id} />)}
  </span>;
}
