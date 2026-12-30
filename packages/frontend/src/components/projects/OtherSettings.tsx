import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { layerName } from "@/lib/agentbase";
import { useAppStore } from "@/stores/app";
import { Card } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { fieldStyle } from "@/components/projects/SettingEditor";

const notes = {
  opencode: "The project root overrides user defaults. Files inside .opencode have higher priority. If both JSON and JSONC exist at a level, that level is ambiguous.",
  pi: "Trusted project settings override the agent directory. The default project trust choice belongs to user settings only.",
  "gemini-cli": "Workspace settings can override user preferences in trusted folders. System settings and runtime flags can override both.",
};

export function OtherSettings({ id }: { id: string }) {
  const agents = useAppStore(s => s.agents);
  const name = (runtime: string) => agents.find(a => a.id === runtime)?.name ?? runtime;
  const [selection, setSelection] = useState("opencode");
  const query = useQuery({ queryKey: ["agentbase", id, "layers"], queryFn: () => api.settingsLayers(id), retry: false });
  if (query.isError) return <Card role="alert" className="text-sm">Additional settings unavailable.
    <Button size="sm" variant="secondary" onClick={() => query.refetch()}>Retry layers</Button>
  </Card>;
  if (!query.data) return <p role="status" className="text-sm text-ink-muted">Checking additional settings…</p>;
  const report = query.data.integrations.find(r => r.runtime === selection) ?? query.data.integrations[0];
  return <section className="space-y-4 text-sm [overflow-wrap:anywhere]">
    <div className="flex flex-wrap justify-between items-center gap-3">
      <h2 className="font-semibold text-[1rem]">Read-only settings</h2>
      <label className="sm:w-60">Agent
        <select aria-label="Read-only agent" className={fieldStyle} value={selection} onChange={e => setSelection(e.target.value)}>
          {query.data.integrations.map(r => <option key={r.runtime} value={r.runtime}>{name(r.runtime)}</option>)}
        </select>
      </label>
    </div>
    <p className="max-w-3xl text-ink-muted leading-relaxed">{notes[report.runtime]} Only the listed paths are compared.
      Other directories, managed policy, custom sources and runtime use remain unknown.</p>
    <div>
      <h3 className="font-medium">Sources by priority</h3>
      <p className="text-xs text-ink-muted mt-1">Lowest first · {new Date(query.data.observedAt).toLocaleString()}</p>
    </div>
    <Card className="divide-y divide-line p-0">
      {report.sources.map(s => <div className="flex flex-wrap gap-x-3 gap-y-1 px-4 py-3 items-center" key={s.path}>
        <span className="text-xs text-ink-muted">{s.priority + 1} · {layerName[s.layer]}</span>
        <code className="flex-1 min-w-32 text-xs">{s.path}</code>
        {s.revision && <span className="text-xs text-ink-muted">Revision {s.revision.slice(0, 10)}</span>}
        {s.extendedSyntax && <span className="text-xs text-ink-muted">JSON extensions</span>}
        <Badge variant={["missing", "parsed"].includes(s.status) ? "default" : "warning"}>{s.status}</Badge>
      </div>)}
    </Card>
    <h3 className="font-medium">Selected declarations</h3>
    <Card className="divide-y divide-line p-0">
      {report.resolutions.map(r => <div key={r.key} className="space-y-2 p-4">
        <div className="flex flex-wrap gap-2 items-center">
          <code>{r.key}</code>
          {r.userOnly && <Badge>User only</Badge>}
          {r.conflict && <Badge variant="warning">Conflicting values</Badge>}
          {r.incomplete && <Badge variant="warning">Incomplete</Badge>}
        </div>
        {report.sources.filter(s => s.values[r.key]).map(s => <div key={s.path}
          className={s.path === r.winner ? "text-xs font-medium text-accent" : "text-xs text-ink-muted"}>
          {s.path} · {s.values[r.key]}{s.path === r.winner ? " · highest file" : r.userOnly && s.layer !== "user" ? " · ignored in this layer" : ""}
        </div>)}
        {!r.winner && <p className="text-xs text-ink-muted">{r.incomplete ? "Winning value unknown" : "No file value"}</p>}
      </div>)}
    </Card>
    <details className="text-xs text-ink-muted">
      <summary className="cursor-pointer">Settings coverage unknown for {query.data.unsupported.length} agents</summary>
      <p className="mt-2 leading-relaxed">{query.data.unsupported.map(name).join(", ")}</p>
    </details>
  </section>;
}
