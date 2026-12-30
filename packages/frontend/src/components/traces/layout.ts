import type { Graph, Relationship } from "@/lib/traces";

export const nodeWidth = 156, nodeHeight = 68;
const column = nodeWidth + 48, row = nodeHeight + 24, gutter = 28;
type Point = { x: number; y: number };

export function connection(r: Relationship) {
  return { from: r.link.via ?? r.link.from, to: r.link.to };
}

// Only resolved structural edges affect placement. A proposed link, generic
// reference or reply can point backwards without moving either endpoint.
export function layout(graph: Pick<Graph, "spans" | "relationships">) {
  const parents = new Map<string, Set<string>>();
  for (const edge of graph.relationships) {
    if (edge.state !== "recorded" || !["parent", "delegation", "handoff"].includes(edge.link.kind)) continue;
    const { from, to } = connection(edge);
    if (!to) continue;
    const sources = parents.get(to) ?? new Set<string>();
    sources.add(from);
    parents.set(to, sources);
  }
  const rank = new Map<string, number>();
  const queue = graph.spans.map(s => s.id);
  for (let k = 0; k < graph.spans.length && rank.size < queue.length; k++) {
    const before = rank.size;
    for (const id of queue) {
      if (rank.has(id)) continue;
      const prior = Array.from(parents.get(id) ?? []);
      if (prior.every(p => rank.has(p))) rank.set(id, 1 + Math.max(-1, ...prior.map(p => rank.get(p)!)));
    }
    if (before === rank.size) break;
  }
  const layers: string[][] = [];
  for (const id of queue) (layers[rank.get(id) ?? 0] ??= []).push(id);
  const height = Math.max(1, ...layers.map(l => l.length)) * row + 20;
  const width = Math.max(1, layers.length) * column - (column - nodeWidth) + 2 * gutter;
  const points = new Map<string, Point>();
  for (let i = 0; i < layers.length; i++) {
    const layer = layers[i];
    const center = (id: string) => {
      const ys = Array.from(parents.get(id) ?? [], p => points.get(p)?.y ?? 0);
      return ys.length ? ys.reduce((a, b) => a + b, 0) / ys.length : 0;
    };
    layer.sort((a, b) => center(a) - center(b));
    layer.forEach((id, index) => points.set(id, {
      x: gutter + i * column,
      y: height / 2 - nodeHeight / 2 + (index - (layer.length - 1) / 2) * row,
    }));
  }
  return { width, height, points };
}

export function pathBetween(a: Point, b: Point, inferred: boolean) {
  const y = a.y + nodeHeight / 2, end = b.y + nodeHeight / 2;
  if (a.x === b.x) {
    const x = a.x + nodeWidth;
    const lane = inferred ? 14 : 24;
    return "M" + x + "," + y + " C" + (x + lane) + "," + y + " " + (x + lane) + "," + end + " " + (x + 4) + "," + end;
  }
  const right = b.x > a.x;
  const x = right ? a.x + nodeWidth : a.x;
  const dest = right ? b.x - 4 : b.x + nodeWidth + 4;
  if (Math.abs(a.x - b.x) > column) {
    const shift = right ? 18 : -18;
    // Long, non-structural edges travel along the top of the map.
    return "M" + x + "," + y + " H" + (x + shift) + " V10 H" + (dest - shift) + " V" + end + " H" + dest;
  }
  const middle = (x + dest) / 2;
  return "M" + x + "," + y + " C" + middle + "," + y + " " + middle + "," + end + " " + dest + "," + end;
}
