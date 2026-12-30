import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { type CodexField, type EditableLayer, type SettingKey } from "@/lib/agentbase";
import { familyNames, type Candidate, type Catalog, type Item, type Scalar } from "@/lib/profiles";
import { choices, names } from "@/components/projects/CodexSettings";
import { fieldStyle } from "@/components/projects/SettingEditor";
import { CandidateInfo, Entry, TargetChoice, ValueField, short } from "@/components/profiles/ProfileParts";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";

const defaults: Record<Scalar["kind"], Scalar> = {
  hooks: { kind: "hooks", enabled: false },
  claude: { kind: "claude", layer: "project", key: "spinnerTipsEnabled", desired: "off" },
  codex: { kind: "codex", key: "web_search", value: "cached" },
};
const keys: SettingKey[] = ["disableAllHooks", "showTurnDuration", "spinnerTipsEnabled"];
const hints: Record<SettingKey, string> = { disableAllHooks: "disable-hooks", spinnerTipsEnabled: "tips", showTurnDuration: "duration" };

function Setting({ spec, set, catalog }: { spec: Scalar; set: (s: Scalar) => void; catalog: Catalog }) {
  const current = spec.kind === "hooks" ? null : spec.kind === "claude" ?
    catalog.claude.sources.find(s => s.layer === spec.layer)?.values[spec.key]
    : catalog.codex.sources.find(s => s.layer === "project")?.values[spec.key];
  return <>
    {spec.kind === "claude" && <>
      <label className="min-w-0">Claude Code setting
        <select value={spec.key} className={fieldStyle} onChange={e => set({ ...spec, key: e.target.value as SettingKey })}>
          {keys.map(k => <option key={k}>{k}</option>)}
        </select>
      </label>
      <label>Target file
        <select value={spec.layer} className={fieldStyle} onChange={e => set({ ...spec, layer: e.target.value as EditableLayer })}>
          <option value="project">Shared project</option><option value="local">Project local</option>
        </select>
      </label>
    </>}
    {spec.kind === "codex" && <label className="min-w-0">Codex setting
      <select value={spec.key} className={fieldStyle} onChange={e => {
        const key = e.target.value as CodexField;
        set({ ...spec, key, value: choices[key]![0] });
      }}>
        {(Object.keys(choices) as CodexField[]).map(k => <option key={k} value={k}>{names[k]}</option>)}
      </select>
    </label>}
    <ValueField spec={spec} set={set} label="Desired value" />
    <p className="self-end pb-2 text-xs text-ink-muted">{spec.kind === "hooks"
      ? "Targets Claude Code and Codex. Enabling hooks may allow automatic commands."
      : "Current declaration · " + (current == null ? "Unknown or unset" : String(current))}</p>
  </>;
}

function EntryBuilder({ catalog, items, add }: { catalog: Catalog; items: Item[]; add: (item: Item) => void }) {
  const [name, setName] = useState<string>();
  const [scalar, set] = useState<Scalar | null>(defaults.hooks);
  const [candidate, choose] = useState<Candidate>();
  const resource = candidate ?? catalog.candidates[0];
  const hint = !scalar ? resource?.family ?? "resource" : scalar.kind === "hooks" ? "hooks" :
    scalar.kind === "claude" ? hints[scalar.key] : scalar.key.split(".").at(-1)!.replaceAll("_", "-");
  const used = (slot: string) => items.some(i => i.slot === slot);
  let suggestion = hint;
  for (let i = 2; used(suggestion); i++) suggestion = hint + "-" + i;
  const slot = name ?? suggestion;
  const invalid = used(slot) || !/^[a-z][a-z0-9-]{0,31}$/.test(slot) || slot.endsWith("-") || slot.includes("--");
  return <Card className="space-y-4 text-sm">
    <h4 className="font-medium">Add a setting or reference</h4>
    <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
      <label>Entry type
        <select className={fieldStyle} value={scalar?.kind ?? "resource"} onChange={e => {
          set(e.target.value === "resource" ? null : defaults[e.target.value as Scalar["kind"]]);
          setName(undefined);
        }}>
          <option value="hooks">Hooks switch · two agents</option>
          <option value="claude">Claude Code setting</option>
          <option value="codex">Codex setting</option>
          <option value="resource">Local resource</option>
        </select>
      </label>
      {scalar ? <Setting spec={scalar} set={set} catalog={catalog} /> :
        <label className="min-w-0 lg:col-span-2">Resource to reference
          <select className={fieldStyle} disabled={!resource} value={resource?.reference ?? ""}
            onChange={e => choose(catalog.candidates.find(c => c.reference === e.target.value))}>
            {!resource && <option value="">No candidates found</option>}
            {catalog.candidates.map(c => <option key={c.reference} value={c.reference}>
              {familyNames[c.family]} · {c.path} · {short(c.revision)}
            </option>)}
          </select>
        </label>}
      <label>Entry ID
        <Input className="mt-1.5" value={slot} onChange={e => setName(e.target.value)} maxLength={32} aria-invalid={invalid} />
        {invalid && <span role="alert" className="text-xs text-warning">Use a unique lowercase ID starting with a letter.</span>}
      </label>
    </div>
    {!scalar && (resource ? <CandidateInfo item={resource} /> : <p className="text-ink-muted">No supported resources in this scan.</p>)}
    <Button variant="secondary" disabled={invalid || (!scalar && !resource) || items.length >= 48} onClick={() => {
      add({ slot, requires: [], spec: scalar ?? {
        kind: "resource", family: resource.family, revision: resource.revision, agents: resource.agents,
      } });
      setName(undefined);
    }}><Plus size={15} />Add entry</Button>
  </Card>;
}

export function EntryEditor({ catalog, items, set }: { catalog: Catalog; items: Item[]; set: (items: Item[]) => void }) {
  const patch = (slot: string, change: Partial<Item>) => set(items.map(item => item.slot === slot ? { ...item, ...change } : item));
  return <div className="space-y-3">
    <h3 className="font-medium">Profile entries · {items.length} of 48</h3>
    {items.length ? <Card className="divide-y divide-line p-0">
      {items.map(item => {
        const { slot, spec } = item;
        const consumers = items.filter(i => i.requires.includes(slot)).map(i => i.slot);
        const possible = spec.kind === "resource" ? catalog.candidates
          .filter(c => c.family === spec.family && c.revision === spec.revision).flatMap(c => c.agents) : [];
        return <div key={slot} className="p-4 space-y-2">
          <div className="flex items-center gap-2 flex-wrap justify-between">
            <h4 className="font-medium text-sm">{slot}</h4>
            <Button variant="ghost" size="sm" disabled={!!consumers.length} aria-label={"Remove " + slot}
              onClick={() => set(items.filter(i => i.slot !== slot))}><Trash2 size={14} />Remove</Button>
          </div>
          <Entry item={item} />
          {!!consumers.length && <p className="text-xs text-ink-muted">Required by {consumers.join(", ")}</p>}
          <details className="text-xs">
            <summary className="cursor-pointer text-accent">Edit {slot}</summary>
            <div className="pt-3 space-y-4">
              {spec.kind === "resource" ?
                <TargetChoice label="Intended agents" values={spec.agents} options={Array.from(new Set([...spec.agents, ...possible]))}
                  set={agents => patch(slot, { spec: { ...spec, agents } })} />
                : <ValueField label={"Value for " + slot} spec={spec} set={next => patch(slot, { spec: next })} />}
              {items.length > 1 && <TargetChoice label="Requires" values={item.requires} options={items.filter(i => i !== item).map(i => i.slot)}
                set={requires => patch(slot, { requires })} />}
            </div>
          </details>
        </div>;
      })}
    </Card> : <p className="text-sm text-ink-muted">No entries yet. Save an empty profile or add entries below.</p>}
    <EntryBuilder catalog={catalog} items={items} add={item => set([...items, item])} />
  </div>;
}
