import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import { layerName, type CodexValue } from "@/lib/agentbase";
import { familyNames, type Candidate, type Difference, type Item, type Origin, type Scalar, type Spec } from "@/lib/profiles";
import { choices } from "@/components/projects/CodexSettings";
import { fieldStyle } from "@/components/projects/SettingEditor";
import { Badge } from "@/components/ui/badge";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";

export const short = (digest: string) => digest.slice(0, 12);
export const toggle = (values: string[], id: string) =>
  values.includes(id) ? values.filter(v => v !== id) : [...values, id];

export function scalarValue(spec: Scalar) {
  if (spec.kind === "hooks") return spec.enabled ? "Enabled" : "Disabled";
  return spec.kind === "claude" ? spec.desired : spec.value;
}
export function title(spec: Spec) {
  if (spec.kind === "resource") return familyNames[spec.family];
  if (spec.kind === "hooks") return "Hooks for Claude Code and Codex";
  if (spec.kind === "claude") return "Claude Code · " + layerName[spec.layer] + " · " + spec.key;
  return "Codex · " + spec.key;
}

export function ValueField({ spec, set, label }: { spec: Scalar; set: (spec: Scalar) => void; label: string }) {
  const options = spec.kind === "claude" ? ["on", "off", "unset"]
    : spec.kind === "hooks" ? ["Disabled", "Enabled"] : choices[spec.key] ?? [];
  function change(value: string) {
    if (spec.kind === "hooks") set({ ...spec, enabled: value === "Enabled" });
    if (spec.kind === "claude") set({ ...spec, desired: value as typeof spec.desired });
    if (spec.kind === "codex") set({ ...spec, value: value as CodexValue });
  }
  return <label className="block min-w-0 text-sm">{label}
    <select className={fieldStyle} value={scalarValue(spec)} onChange={e => change(e.target.value)}>
      {options.map(v => <option key={v}>{v}</option>)}
    </select>
  </label>;
}

export function OriginLabel({ origin }: { origin: Origin | null }) {
  if (!origin) return <Badge>Local</Badge>;
  return <Badge variant="accent">{origin.kind} · {origin.collection} · release {origin.release}</Badge>;
}

export function CandidateInfo({ item }: { item: Candidate }) {
  const view = item.family === "hook" ? "hooks" : item.family === "mcp" ? "health" : "context";
  return <div className="space-y-1.5 text-xs [overflow-wrap:anywhere]">
    <p>{layerName[item.layer]} · <code>{item.path}</code></p>
    <p className="text-ink-muted">Local revision <code>{item.revision}</code></p>
    <p className="text-ink-muted">Potential consumers · {item.agents.join(", ")}</p>
    {item.missing > 0 && <p className="text-warning">Missing dependencies · {item.missing}</p>}
    {item.unverified > 0 && <p className="text-warning">Unverified dependencies or incomplete scan · {item.unverified}</p>}
    {item.executable && <p>May run code. Inspect the local declaration and scripts before mapping.</p>}
    <Link className="text-accent hover:underline" to={"?view=" + view + "&resource=" + item.reference} target="_blank" rel="noopener noreferrer">
      Review local evidence in a new tab
    </Link>
  </div>;
}

export function Entry({ item }: { item: Item }) {
  const { spec } = item;
  return <div className="min-w-0 text-sm space-y-1 [overflow-wrap:anywhere]">
    <p>{title(spec)} · {spec.kind === "resource" ? spec.agents.join(", ") : scalarValue(spec)}</p>
    {spec.kind === "resource" && <code className="block text-xs text-ink-muted">{spec.revision}</code>}
    {!!item.requires.length && <p className="text-xs">Requires {item.requires.join(", ")}</p>}
  </div>;
}

export function Differences({ rows }: { rows: Difference[] }) {
  if (!rows.length) return <p className="text-sm text-ink-muted">No entry differences.</p>;
  return <ul className="divide-y divide-line">
    {rows.map(({ slot, before, after }) => <li key={slot} className="py-3 space-y-1.5">
      <p className="font-medium text-sm">{slot} · {before && after ? "Change" : before ? "Remove" : "Add"}</p>
      {before && <div className="border-l-2 border-warning pl-3">
        <span className="text-xs text-ink-muted">Before</span><Entry item={before} />
      </div>}
      {after && <div className="border-l-2 border-accent pl-3">
        <span className="text-xs text-ink-muted">After</span><Entry item={after} />
      </div>}
    </li>)}
  </ul>;
}

export function ProfileDialog({ title, description, children, close, pending }: {
  title: string; description: string; children: ReactNode; close: () => void; pending?: boolean;
}) {
  return <Dialog open onOpenChange={open => { if (!open && !pending) close(); }}>
    <DialogContent className="bg-surface w-[calc(100vw-2rem)] max-w-2xl max-h-[90dvh] overflow-y-auto space-y-4 [overflow-wrap:anywhere]">
      <DialogTitle className="pr-6 leading-snug">{title}</DialogTitle>
      <DialogDescription>{description}</DialogDescription>
      {children}
    </DialogContent>
  </Dialog>;
}

export function Document({ document }: { document: string }) {
  return <details className="text-sm">
    <summary className="cursor-pointer font-medium">Portable JSON</summary>
    <pre className="my-2 bg-base rounded-lg p-3 text-xs whitespace-pre-wrap [overflow-wrap:anywhere]">{document}</pre>
  </details>;
}

export function TargetChoice({ values, options, set, label }: {
  values: string[]; options: string[]; set: (v: string[]) => void; label: string;
}) {
  return <fieldset className="space-y-2">
    <legend className="text-sm font-medium">{label}</legend>
    <div className="flex flex-wrap gap-2">
      {options.map(id => <label key={id} className="inline-flex items-center gap-2 rounded-md border border-line px-2.5 py-1.5 text-xs cursor-pointer has-[:checked]:border-accent/60 has-[:checked]:bg-accent/5">
        <input className="accent-accent" type="checkbox" checked={values.includes(id)} onChange={() => set(toggle(values, id))} />{id}
      </label>)}
    </div>
  </fieldset>;
}
