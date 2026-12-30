import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { layerName, type SettingsLayers } from "@/lib/agentbase";
import { useAppStore } from "@/stores/app";
import { Card } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { fieldStyle } from "@/components/projects/SettingEditor";

type Report = SettingsLayers["integrations"][number];
type Agent = Report["runtime"];

const notes: Record<Agent, string> = {
  opencode: "The project root overrides user defaults. Files in .opencode have higher priority. JSON and JSONC at the same level leave that level ambiguous.",
  pi: "Trusted project settings override the agent directory. The default project trust choice belongs to user settings only.",
  "gemini-cli": "Workspace settings can override user preferences in trusted folders. System settings and runtime flags can override both.",
  "github-copilot": "Copilot CLI reads personal overrides after repository settings. Both can override selected user keys. Stored tool approvals and sign-in state are separate.",
  amp: "Amp uses literal keys with dots. Workspace choices can override skill discovery. Project declarations for unrestricted access and runner secrets are ignored.",
  zed: "Zed requires worktree trust to apply project settings. Support for project overrides on these agent fields is uncertain, so competing declarations have no confirmed winner.",
  antigravity: "These are Antigravity CLI preferences. Session overrides, individual permission rules and workspace hooks may change what is allowed.",
  warp: "Only the Linux stable settings file is checked. The selected profile and any command rules are unknown.",
  goose: "These are user tool approval and telemetry preferences. Environment overrides, recipes and extension policies are outside this check.",
  "hermes-agent": "The chosen home supplies approval and redaction preferences. Profile selection, unattended sessions and environment overrides can change behavior.",
  continue: "Continue CLI can select another configuration at startup. Counts describe lists in the default file. AgentBase never imports a TypeScript configuration.",
  roo: "This is the project modes file. Global modes live in the editor profile. A count cannot establish which named mode wins.",
  cursor: "Cursor hook entries are counted per user and project file. Plugin hooks and the active client are unknown. Commands stay private and never run during inspection.",
  windsurf: "Cascade combines system, user and workspace hooks. The system file is outside this check. Counts include every list entry without reading out commands.",
  "deepseek-harness": "DeepSeek combines plugin bundles, a profile patch, the user patch and startup overrides. Only the user patch revision is checked. No plugin or expression is loaded.",
  cline: "Only the global settings revision is checked. Cline project rules and hooks are separate. Provider credentials and application state are outside this check.",
};
const collections: Record<string, string> = {
  customModes: "Custom modes", hookEntries: "Hook entries", rules: "Rules", mcpServers: "MCP servers", models: "Models",
};

function Sources({ report, time }: { report: Report; time: number }) {
  const compare = report.resolutions.length > 0 && report.sources.length > 1;
  const read = new Set(report.sources.map(s => s.layer));
  const missing = (Object.keys(layerName) as (keyof typeof layerName)[])
    .filter(layer => !read.has(layer)).map(layer => layerName[layer].toLowerCase());
  return <div className="space-y-2">
    <div className="flex flex-wrap items-baseline justify-between gap-2">
      <h3 className="font-medium">{compare ? "Sources by priority" : "Inspected sources"}</h3>
      <p className="text-xs text-ink-muted">{compare && "Lowest first · "}{new Date(time).toLocaleString()}</p>
    </div>
    <Card className="divide-y divide-line p-0">
      {report.sources.map(s => <div className="space-y-2 px-4 py-3 text-xs" key={s.path}>
        <div className="flex flex-wrap gap-x-3 gap-y-1 items-center">
          <span className="text-ink-muted">{compare && (s.priority + 1) + " · "}{layerName[s.layer]}</span>
          <code className="flex-1 min-w-32">{s.path}</code>
          {s.revision && <span className="text-ink-muted">Revision {s.revision.slice(0, 10)}</span>}
          {s.extendedSyntax && <span className="text-ink-muted">JSON extensions</span>}
          <Badge variant={["missing", "parsed", "observed"].includes(s.status) ? "default" : "warning"}>{s.status}</Badge>
        </div>
        {s.status === "invalid" && <p className="text-ink-muted">
          {report.format === "yaml" ? "Invalid or unsupported YAML. Aliases, tags, directives and merge keys are excluded." :
            "The file does not match the supported format."}
        </p>}
        {s.status === "unreadable" && <p className="text-ink-muted">Check permissions, links, directory overrides and the 512 KiB file limit.</p>}
        {s.status === "ambiguous" && <p className="text-ink-muted">The file contains a duplicate key.</p>}
        {Object.entries(s.counts).length > 0 && <div className="flex flex-wrap gap-x-5 gap-y-2">
          {Object.entries(s.counts).map(([key, total]) => <span key={key}>
            {collections[key] ?? key} · {total ?? "Unknown structure"}
          </span>)}
        </div>}
      </div>)}
    </Card>
    {missing.length > 0 && <p className="text-xs text-ink-muted">Unchecked layers · {missing.join(", ")}</p>}
  </div>;
}

function Values({ report }: { report: Report }) {
  if (!report.resolutions.length) return <p className="text-ink-muted">
    {report.format === "opaque" ? "Revision only." : "Structure only."} Effective values and precedence remain unknown.
  </p>;
  return <div className="space-y-2">
    <h3 className="font-medium">Selected declarations</h3>
    <Card className="divide-y divide-line p-0">
      {report.resolutions.map(r => <div key={r.key} className="space-y-2 px-4 py-3">
        <div className="flex flex-wrap gap-2 items-center">
          <code className="text-[13px]">{r.key}</code>
          {r.scope === "user" && <Badge>User only</Badge>}
          {r.conflict && <Badge variant="warning">Conflicting values</Badge>}
          {r.incomplete && <Badge variant="warning">Incomplete</Badge>}
        </div>
        {report.sources.filter(s => s.values[r.key]).map(s => <div key={s.path}
          className={s.path === r.winner ? "text-xs font-medium text-ink" : "text-xs text-ink-muted"}>
          {s.path} · {s.values[r.key]}{s.path === r.winner ? " · highest file" :
            r.scope === "user" && s.layer !== "user" ? " · ignored in this layer" :
            r.scope === "unverifiedProject" && s.layer !== "user" ? " · project support unknown" : ""}
        </div>)}
        {!r.winner && <p className="text-xs text-ink-muted">{r.incomplete ? "Winning value unknown" : "No file value"}</p>}
      </div>)}
    </Card>
  </div>;
}

function issue(r: Report) {
  return r.resolutions.some(v => v.incomplete || v.conflict) ||
    r.sources.some(s => ["invalid", "unreadable", "ambiguous"].includes(s.status) ||
      Object.values(s.counts).includes(null));
}

export function OtherSettings({ id }: { id: string }) {
  const agents = useAppStore(s => s.agents);
  const name = (runtime: string) => agents.find(a => a.id === runtime)?.name ?? runtime;
  const [selection, setSelection] = useState("opencode");
  const query = useQuery({ queryKey: ["agentbase", id, "layers"], queryFn: () => api.settingsLayers(id), retry: false });
  if (query.isError) return <Card role="alert" className="text-sm">Additional settings unavailable.
    <Button size="sm" variant="secondary" onClick={() => query.refetch()}>Retry layers</Button>
  </Card>;
  if (!query.data) return <p role="status" className="text-sm text-ink-muted">Checking additional settings…</p>;
  const reports = [...query.data.integrations].sort((a,b) => name(a.runtime).localeCompare(name(b.runtime)));
  const report = reports.find(r => r.runtime === selection) ?? reports[0];
  if (!report) return <p className="text-sm text-ink-muted">No additional settings adapters available.</p>;
  const found = reports.filter(r => r.sources.some(s => s.revision)).length;
  const issues = reports.filter(issue);
  return <section className="space-y-4 text-sm [overflow-wrap:anywhere]" aria-label="Read-only settings">
    <div className="flex flex-wrap justify-between items-center gap-3">
      <div className="space-y-1">
        <h2 className="font-semibold text-[1rem]">Read-only settings</h2>
        <p className="text-xs text-ink-muted">Files found for {found} of {reports.length} agents · {issues.length} with conflicts or gaps</p>
      </div>
      <label className="w-full sm:w-72">Agent
        <select aria-label="Read-only agent" className={fieldStyle} value={report.runtime} onChange={e => setSelection(e.target.value)}>
          {reports.map(r => <option key={r.runtime} value={r.runtime}>
            {name(r.runtime)}{issue(r) ? " · Review" : r.sources.some(s => s.revision) ? " · Files found" : ""}
          </option>)}
        </select>
      </label>
    </div>
    <p className="max-w-3xl text-ink-muted leading-relaxed">{notes[report.runtime]}</p>
    <Sources report={report} time={query.data.observedAt} />
    <Values report={report} />
    <p className="text-xs text-ink-muted leading-relaxed">Only listed sources are checked. Other directories, managed policy, defaults and actual runtime use remain unknown.</p>
  </section>;
}
