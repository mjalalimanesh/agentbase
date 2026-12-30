import { useState } from "react";
import { fieldStyle, ReviewEdit } from "@/components/projects/SettingEditor";
import { layerName, type CodexField, type CodexReport, type CodexValue } from "@/lib/agentbase";
import { timeText } from "@/lib/activity";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";

export const names: Record<CodexField, string> = {
  approval_policy: "Shell approval policy", sandbox_mode: "Sandbox scope",
  default_permissions: "Permission profile", web_search: "Web search",
  "sandbox_workspace_write.network_access": "Workspace network access", "features.hooks": "Hooks feature",
};
export const choices: Partial<Record<CodexField, CodexValue[]>> = {
  approval_policy: ["on-request", "never"], web_search: ["disabled", "cached", "live"],
  "sandbox_workspace_write.network_access": ["disabled", "enabled"], "features.hooks": ["disabled", "enabled"],
};

function EditCodex({ id, revision, field, current }: { id: string; revision: string; field: CodexField; current: CodexValue }) {
  const options = choices[field]?.filter(v => v !== current) ?? [];
  const [value, choose] = useState<CodexValue>();
  const next = value && options.includes(value) ? value : options[0];
  if (!next) return null;
  return (
    <ReviewEdit label={"Edit " + names[field]} id={id} edit={{ operation: "codex", key: field, value: next, revision }}>
      <code className="text-sm [overflow-wrap:anywhere]">{field}</code>
      <label className="block text-sm">New value · currently {current}
        <select value={next} className={fieldStyle} onChange={e => choose(e.target.value as CodexValue)}>
          {options.map(v => <option key={v} value={v}>{v}</option>)}
        </select>
      </label>
    </ReviewEdit>
  );
}

export function CodexSettings({ id, report }: { id: string; report: CodexReport }) {
  const project = report.sources.find(s => s.layer === "project");
  return (
    <div className="space-y-4">
      <h2 className="font-semibold">Codex settings</h2>
      <p className="text-sm text-ink-muted max-w-3xl">
        Comparing the project root with user defaults. The project file takes priority only when Codex trusts this project.
        Child directories, profiles, flags, managed policy and runtime use are unknown.
      </p>
      <p className="text-xs text-ink-muted">Observed {timeText(report.observedAt)}</p>
      {report.mixedPermissions && <p className="border-l-2 border-warning pl-3 text-sm">Both permission profiles and sandbox settings are declared. The resulting scope is unknown.</p>}
      <div className="grid gap-3 lg:grid-cols-2">
        {report.sources.map(s => <Card key={s.path} className="text-sm space-y-2 min-w-0">
          <div className="flex items-center flex-wrap gap-2 justify-between">
            <span className="font-medium">{layerName[s.layer]}</span>
            <Badge variant={["parsed", "missing"].includes(s.status) ? "default" : "warning"}>{s.status}</Badge>
          </div>
          <code className="text-xs text-ink-muted [overflow-wrap:anywhere]">{s.path}</code>
          {s.revision && <p className="text-xs text-ink-muted">Revision {s.revision.slice(0, 12)}</p>}
          {s.extraRoots != null && <p>Additional writable roots · {s.extraRoots}</p>}
          {s.inlineHooks && <p>Inline hooks declared. Handler details are unavailable.</p>}
          {s.mcpCount != null && <p>MCP declarations · {s.mcpCount}</p>}
          {s.hasProfiles && <p>Profile declarations require separate review.</p>}
        </Card>)}
      </div>
      <Card className="p-0 divide-y divide-line">
        {report.resolutions.map(r => (
          <div key={r.key} className="p-4 space-y-3 text-sm">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="font-medium">{names[r.key]}</h3>
              {r.editable && r.value && project?.revision &&
                <EditCodex id={id} revision={project.revision} field={r.key} current={r.value} />}
            </div>
            <code className="block text-xs text-ink-muted [overflow-wrap:anywhere]">{r.key}</code>
            <div className="flex items-center gap-2 flex-wrap">
              {report.sources.map(s => s.values[r.key] && <Badge key={s.layer} variant={r.winner === s.layer ? "accent" : "default"}>
                {layerName[s.layer]} · {s.values[r.key]}{r.winner === s.layer ? " · highest file" : ""}
              </Badge>)}
              {r.conflict && <Badge variant="warning">Conflicting declarations</Badge>}
              {r.incomplete && <Badge variant="warning">Incomplete</Badge>}
              {!r.winner && <span className="text-ink-muted">{r.incomplete ? "Winning value unknown" : "No file value"}</span>}
            </div>
          </div>
        ))}
      </Card>
    </div>
  );
}
