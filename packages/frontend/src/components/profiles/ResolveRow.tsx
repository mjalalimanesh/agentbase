import { Link } from "react-router-dom";
import type { Candidate, Decision, Row, Spec } from "@/lib/profiles";
import { CandidateInfo, short, title, ValueField } from "@/components/profiles/ProfileParts";
import { fieldStyle } from "@/components/projects/SettingEditor";
import { Badge } from "@/components/ui/badge";

const notes: Record<string, string> = {
  unsupportedAgent: "This agent has no supported mapping for this entry.",
  missingSource: "A required file or supported field is missing or unreadable.",
  unknownValue: "This structure or value cannot be changed safely.",
  lowerPriority: "A project-local override may take priority.",
  missingBinding: "No local match. Choose a compatible resource or skip.",
  multipleMatches: "Multiple local copies match this revision. Select one explicitly.",
  executableReview: "May run code. Review the local resource before mapping it.",
  differentPin: "Local exception · this revision differs from the profile.",
  mappingChanged: "The mapped resource changed. Inspect and map it again.",
  missingDependency: "A required dependency is missing or unresolved.",
  unverifiedDependency: "Some dependencies could not be verified.",
  approvalChange: "This changes when the agent can ask for permission.",
  accessExpansion: "Potential access expansion. Review the impact below.",
  sharedFile: "Shared changes can affect other project users.",
  unset: "Removing a value can expose lower-priority settings.",
  override: "Using a value just for this agent.",
  hookSwitch: "This switch can affect all configured handlers.",
};
const states: Record<Row["state"], string> = {
  matched: "Matches", add: "Add", change: "Change", remove: "Remove", missing: "Missing",
  conflict: "Conflict", unsupported: "Unsupported", mapped: "Mapped", kept: "Keep local", skipped: "Skipped",
};

export function ResolveRow({ row, spec, candidates, decision, set }: {
  row: Row; spec: Spec; candidates: Candidate[]; decision?: Decision; set: (decision?: Decision) => void;
}) {
  const resources = spec.kind === "resource" ? candidates.filter(c => c.family === spec.family && c.agents.includes(row.target)) : [];
  const mapped = decision?.mode === "map" ? resources.find(c => c.reference === decision.reference && c.revision === decision.revision) : undefined;
  const local = mapped ?? resources.find(c => c.reference === row.reference && c.revision === row.actual);
  const unsupported = row.notes.includes("unsupportedAgent");
  const readonly = unsupported || row.notes.includes("missingSource") || row.notes.includes("unknownValue");
  const key = (c: Candidate) => c.reference + "/" + c.revision;
  const selected = decision?.mode === "map" ? (mapped ? key(mapped) : "expired") : decision?.mode ?? "";
  function choose(value: string) {
    if (!value) return set();
    if (value === "override" && spec.kind !== "resource") return set({ mode: "override", spec });
    if (value === "skip" || value === "keep" || value === "replace") return set({ mode: value });
    const c = resources.find(item => key(item) === value);
    if (c) set({ mode: "map", reference: c.reference, revision: c.revision });
  }
  const native = spec.kind === "hooks" && !unsupported ?
    (row.target === "claude-code" ? "disableAllHooks · true disables hooks" : "features.hooks") : title(spec);
  const label = row.slot + " for " + row.target;
  const current = row.actual ?? (readonly || spec.kind === "resource" ? "Unknown" : "Unset");
  return <li className="p-4 grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(12rem,17rem)] text-sm [overflow-wrap:anywhere]">
    <div className="min-w-0 space-y-2">
      <div className="flex flex-wrap items-center gap-2">
        <h4 className="font-medium">{row.slot} · {row.target}</h4>
        <Badge variant={row.blocked ? "warning" : row.selected ? "accent" : "default"}>{states[row.state]}</Badge>
        {row.blocked && <span className="text-xs text-warning">Review needed</span>}
      </div>
      <p className="text-xs text-ink-muted">{native}{row.path && !local && <> · <code>{row.path}</code></>}</p>
      {row.desired && (spec.kind === "resource" ?
        <div className="text-xs">
          {!local && <p>Local · <code>{row.actual ? short(row.actual) : "Unknown"}</code></p>}
          <p>Requested · <code>{row.desired}</code></p>
        </div> : <p>Local <strong>{current}</strong> → Desired <strong>{row.desired}</strong></p>)}
      {!!row.notes.length && <ul className="space-y-1 text-xs">
        {row.notes.filter(note => !(note === "executableReview" && local)).map(note => <li key={note} className={["accessExpansion", "approvalChange", "mappingChanged", "differentPin"].includes(note) ? "text-warning" : "text-ink-muted"}>
          {notes[note] ?? "An unknown constraint needs review."}
        </li>)}
      </ul>}
      {row.dependencies.length > 0 && <p className="text-xs text-warning">Waiting for {row.dependencies.join(", ")}</p>}
      {local ? <CandidateInfo item={local} /> : spec.kind === "resource" && row.consumers.length > 1 &&
        <p className="text-xs">Potential consumers · {row.consumers.join(", ")}</p>}
    </div>
    <div className="min-w-0 space-y-2">
      <label className="block text-xs text-ink-muted">Decision
        <select className={fieldStyle} value={selected} aria-label={"Decision for " + label} onChange={e => choose(e.target.value)}>
          <option value="">{row.state === "matched" ? "Use match" : "Review"}</option>
          {selected === "expired" && <option value="expired" disabled>Mapping changed</option>}
          {spec.kind === "resource" ? resources.map(c => <option key={key(c)} value={key(c)}>
            Map · {c.path} · {short(c.revision)}
          </option>) : !unsupported && <>
            <option value="keep">Keep local value</option>
            {!readonly && <option value="replace">Replace with profile</option>}
            {!readonly && <option value="override">Override for this agent</option>}
          </>}
          <option value="skip">Skip entry</option>
        </select>
      </label>
      {decision?.mode === "override" && <ValueField label={"Override " + label} spec={decision.spec}
        set={next => set({ mode: "override", spec: next })} />}
      {decision?.mode === "map" && <p className="text-xs text-ink-muted">This pins a local reference. It will stay in place.</p>}
      {spec.kind === "resource" && !local && resources.length === 0 && <Link to="?view=context" target="_blank" rel="noopener noreferrer"
        className="block text-xs text-accent">Inspect project resources</Link>}
    </div>
  </li>;
}
