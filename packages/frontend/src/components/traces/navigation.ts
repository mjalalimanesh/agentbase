import type { Graph, Relationship, Span } from "@/lib/traces";
import { formats, human, role, title } from "@/components/traces/display";

export type Scope = "all" | "failure" | "open" | "gap" | "transfer" | "task" | "upstream" | "downstream";
export interface Selection { query: string; scope: Scope; anchor?: string }
export const allSteps: Selection = { query: "", scope: "all" };

const members = ({ link }: Relationship) => [link.from, link.to, link.via].filter((id): id is string => !!id);

export function indexSteps(graph: Graph) {
  const gaps = new Set(graph.gaps.map(g => g.span));
  const transfers = new Set<string>();
  const ids = new Map<string, string[]>();
  for (const s of graph.spans) {
    if (s.gaps.length) gaps.add(s.id);
    if (s.role === "handoff") transfers.add(s.id);
    const related = [s.id, s.sourceTrace, s.task, s.attemptId, s.call, s.operation, ...s.measurements.map(m => m.id)];
    ids.set(s.id, related.filter((id): id is string => !!id));
  }
  for (const edge of graph.relationships) {
    for (const id of members(edge)) {
      ids.get(id)?.push(edge.link.id);
      if (edge.state === "unresolved" || edge.timingMismatch) gaps.add(id);
      if (edge.state === "recorded" && ["handoff", "delegation"].includes(edge.link.kind)) transfers.add(id);
    }
  }
  for (const finding of graph.findings) ids.get(finding.span)?.push(finding.id, finding.source);
  return { gaps, transfers, ids };
}

type Index = ReturnType<typeof indexSteps>;

// Traverse the authoritative work edges, preserving direction. Include any
// carrier for context without treating it as a new sender or recipient.
function path(graph: Graph, anchor: string, upstream: boolean) {
  const work = new Set(graph.workLinks);
  const next = new Map<string, { endpoint: string; via: string | null }[]>();
  for (const { link } of graph.relationships) {
    if (!work.has(link.id) || !link.to) continue;
    const start = upstream ? link.to : link.from;
    const endpoint = upstream ? link.from : link.to;
    const edges = next.get(start) ?? [];
    edges.push({ endpoint, via: link.via });
    next.set(start, edges);
  }
  const visited = new Set<string>();
  const result = new Set<string>();
  const pending = [anchor];
  while (pending.length) {
    const current = pending.pop()!;
    if (visited.has(current)) continue;
    visited.add(current);
    result.add(current);
    for (const { endpoint, via } of next.get(current) ?? []) {
      pending.push(endpoint);
      if (via) result.add(via);
    }
  }
  return result;
}

function inScope(graph: Graph, selection: Selection, index: Index): (s: Span) => boolean {
  const { scope, anchor } = selection;
  switch (scope) {
    case "all": return () => true;
    case "failure": return s => s.outcome === "failed";
    case "open": return s => s.outcome === "open";
    case "transfer": return s => index.transfers.has(s.id);
    case "gap": return s => index.gaps.has(s.id);
    case "task": {
      const task = graph.spans.find(s => s.id === anchor)?.task;
      return s => !!task && s.task === task;
    }
    case "upstream":
    case "downstream": {
      const ids = anchor && path(graph, anchor, scope === "upstream");
      return s => !!ids && ids.has(s.id);
    }
  }
}

export function filterSteps(graph: Graph, selection: Selection, index: Index) {
  const terms = selection.query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length && selection.scope === "all") return graph;
  const match = inScope(graph, selection, index);
  const spans = graph.spans.filter((s, i) => {
    if (!match(s)) return false;
    const text = [title(s), role(s), s.role, s.outcome, s.runtime, s.runtime?.replaceAll("-", " "),
      s.format, formats[s.format], s.stage && human(s.stage)].join(" ").toLowerCase();
    return terms.every(term => {
      if (/^\d{1,3}$/.test(term)) return i + 1 === Number(term);
      const ref = term.replace(/^#/, "");
      if (ref && (term.startsWith("#") || /^[0-9a-f]{6,}$/.test(term))) {
        return index.ids.get(s.id)?.some(id => id.startsWith(ref));
      }
      return text.includes(term);
    });
  });
  const shown = new Set(spans.map(s => s.id));
  const structural = selection.scope === "upstream" || selection.scope === "downstream"
    ? new Set(graph.workLinks) : undefined;
  const relationships = graph.relationships.filter(edge =>
    (!structural || structural.has(edge.link.id)) && members(edge).every(id => shown.has(id)));
  return { spans, relationships };
}
