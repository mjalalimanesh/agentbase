import { useSearchParams } from "react-router-dom";
import { OtherSettings } from "@/components/projects/OtherSettings";
import { ChangeSets } from "@/components/projects/ChangeSets";
import { CodexSettings } from "@/components/projects/CodexSettings";
import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import type { Layer, Rule, SettingKey } from "@/lib/agentbase";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

import { layerName } from "@/lib/agentbase";
import { EditSetting, Recovery } from "@/components/projects/SettingEditor";
const status = {
  invalid: "Invalid or unsupported syntax",
  ambiguous: "Duplicate keys",
  unreadable: "Unreadable or unsafe path",
  missing: "Missing",
  parsed: "Read",
};
const labels: Record<SettingKey, string> = {
  disableAllHooks: "Disable hooks",
  showTurnDuration: "Show turn duration",
  spinnerTipsEnabled: "Show tips",
};

function Rules({ rules }: { rules: Rule[] }) {
  const order = { deny: 0, ask: 1, allow: 2 };
  const sorted = [...rules].sort((a, b) => order[a.policy] - order[b.policy]);
  return (
    <section aria-label="Declared permissions" className="space-y-3">
      <h3 className="font-medium">Declared permissions</h3>
      <p className="text-sm text-ink-muted">
        Claude Code combines rule lists. For matching actions, deny takes priority over ask, then allow.
        Patterns are hidden. Other policies and runtime decisions may apply.
      </p>
      {!rules.length ? <Card className="text-sm text-ink-muted">No readable permission rules found.</Card> : (
        <Card className="divide-y divide-line p-0">
          {sorted.map(rule => {
            const competing = sorted.find(other => other.id === rule.id && order[other.policy] < order[rule.policy]);
            return (
              <div className="flex flex-wrap items-center gap-x-4 gap-y-2 p-3 text-sm" key={rule.id + rule.policy + rule.layer}>
                <Badge variant={rule.policy === "allow" && rule.broad ? "warning" : "default"}>{rule.policy}</Badge>
                <span className="capitalize">{rule.tool}</span>
                <code className="text-xs text-ink-muted">#{rule.id.slice(0, 10)}</code>
                <span className="text-xs text-ink-muted">{layerName[rule.layer]}</span>
                {rule.broad && <span className="text-xs text-ink-muted">Unrestricted pattern</span>}
                {competing && <span className="text-xs font-medium">Same pattern · {layerName[competing.layer]} {competing.policy} takes priority</span>}
              </div>
            );
          })}
        </Card>
      )}
    </section>
  );
}

export function ProjectSettings({ id }: { id: string }) {
  const [params, setParams] = useSearchParams();
  const codex = params.get("runtime") === "codex";
  const others = params.get("runtime") === "others";
  const report = useQuery({
    queryKey: ["agentbase", id, "codex"],
    queryFn: () => api.codexSettings(id),
    retry: false,
  });
  const query = useQuery({
    queryKey: ["agentbase", id, "settings"],
    queryFn: () => api.projectSettings(id),
    retry: false,
  });
  if (query.isError) return (
    <Card className="flex items-center gap-4" role="alert">
      Settings unavailable.
      <Button variant="secondary" size="sm" onClick={() => query.refetch()}>Retry settings</Button>
    </Card>
  );
  if (!query.data) return <p className="text-sm text-ink-muted" role="status">Reading settings…</p>;
  const { sources, resolutions, observedAt } = query.data;
  const sets = query.data.editable && params.get("runtime") === "changes";
  const layers: Layer[] = ["local", "project", "user"];
  return (
    <div className="space-y-5">
      <div role="group" aria-label="Settings integration" className="flex flex-wrap gap-2">
        <Button size="sm" variant={codex || sets || others ? "secondary" : "primary"} aria-pressed={!codex && !sets && !others} onClick={() => setParams({ view: "settings" })}>Claude Code</Button>
        <Button size="sm" variant={codex ? "primary" : "secondary"} aria-pressed={codex} onClick={() => setParams({ view: "settings", runtime: "codex" })}>Codex</Button>
        <Button size="sm" variant={others ? "primary" : "secondary"} aria-pressed={others}
          onClick={() => setParams({ view: "settings", runtime: "others" })}>Other agents</Button>
        {query.data.editable && <Button size="sm" variant={sets ? "primary" : "secondary"} aria-pressed={sets}
          onClick={() => setParams({ view: "settings", runtime: "changes" })}>Change sets</Button>}
      </div>
      {others ? <OtherSettings id={id} /> : sets ? <ChangeSets key={id} id={id} settings={query.data} codex={report.data} /> : codex ? report.isError ? <Card role="alert">Codex settings unavailable. <Button variant="secondary" onClick={() => report.refetch()}>Retry Codex</Button></Card>
        : report.data ? <CodexSettings id={id} report={report.data} /> : <p role="status">Reading Codex settings…</p>
        : <>
      <div className="space-y-2">
        <h2 className="font-semibold">Claude Code settings</h2>
        <p className="text-sm text-ink-muted max-w-3xl">
          Project local settings take precedence over shared project settings, then user settings.
          This view compares files only. Managed policy, launch flags and runtime use are unknown.
        </p>
        <p className="text-xs text-ink-muted">Observed {new Date(observedAt).toLocaleString()}</p>
      </div>
      <div className="grid gap-3 lg:grid-cols-3">
        {layers.map(layer => {
          const source = sources.find(s => s.layer === layer)!;
          return (
            <Card className="space-y-2" key={layer}>
              <div className="flex flex-wrap gap-2 items-center justify-between">
                <span className="font-medium text-sm">{layerName[source.layer]}</span>
                <Badge variant={["parsed", "missing"].includes(source.status) ? "default" : "warning"}>{status[source.status]}</Badge>
              </div>
              <code className="block text-xs text-ink-muted [overflow-wrap:anywhere]">{source.path}</code>
              {source.extendedSyntax && <p className="text-xs text-ink-muted">JSON extensions detected. Runtime acceptance unknown.</p>}
              {source.revision && <p className="text-xs text-ink-muted">Revision {source.revision.slice(0, 12)}</p>}
              {!!source.unknownKeys && <p className="text-xs text-ink-muted">{source.unknownKeys} other top-level keys</p>}
            </Card>
          );
        })}
      </div>
      <Card className="divide-y divide-line p-0">
        {resolutions.map(r => (
          <div key={r.key} className="p-4 space-y-3">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="font-medium text-sm">{labels[r.key]}</h3>
              <code className="text-xs text-ink-muted">{r.key}</code>
              {r.conflict && <Badge variant="warning">Conflicting values</Badge>}
              {r.incomplete && <Badge variant="warning">Incomplete</Badge>}
              {query.data?.editable && <EditSetting id={id} setting={r.key} sources={sources} />}
            </div>
            <div className="flex flex-wrap gap-2 text-sm">
              {layers.map(layer => {
                const source = sources.find(s => s.layer === layer)!;
                const value = source.values[r.key];
                if (value == null) return null;
                return (
                  <Badge key={layer} variant={layer === r.winner ? "accent" : "default"}>
                    {layerName[layer]} · {String(value)} {layer === r.winner ? " · highest file" : ""}
                  </Badge>
                );
              })}
              {r.value == null && <span className="text-ink-muted">{r.incomplete ? "Winning value unknown" : "No file value"}</span>}
            </div>
          </div>
        ))}
      </Card>
      <Rules rules={sources.flatMap(s => s.rules)} />
      </>}
      {!sets && !others && (query.data.editable
        ? <Recovery id={id} sources={sources} codexRevision={report.data?.sources.find(s => s.layer === "project")?.revision} />
        : <p className="text-sm text-ink-muted">File editing is available on Linux.</p>)}
    </div>
  );
}
