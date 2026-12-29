import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { Terminal } from "lucide-react";
import { api } from "@/lib/api";
import {
  layerName, type Hook, type HookMatcher, type HookMutation, type HookSource,
  type HookTrigger, type ScriptDraft, type EditableLayer,
} from "@/lib/agentbase";
import { runtimeName, timeText } from "@/lib/activity";
import { Card } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";
import { ReviewEdit, fieldStyle } from "@/components/projects/SettingEditor";

const matchers = { any: "All", bash: "Bash", read: "Read", write: "Write", edit: "Edit", editOrWrite: "Edit or Write", custom: "Custom pattern hidden" };
const baseNames = { sessionStart: "Session start directory", runtimeDirectory: "Runtime working directory", gitRoot: "Git root" };
const descriptions: Record<string, string> = {
  SessionStart: "When a session starts",
  PreToolUse: "Before a matching tool runs",
  PostToolUse: "After a matching tool runs",
  PostToolUseFailure: "When a matching tool fails",
  Stop: "When the agent finishes a response",
  UserPromptSubmit: "When a prompt is submitted",
  PermissionRequest: "When permission is requested",
};
type Destination = { layer: EditableLayer; revision: string };

function EditScript({ id, target, hook }: { id: string; target: Destination; hook?: Hook }) {
  const [trigger, setTrigger] = useState<HookTrigger>("PreToolUse");
  const [matcher, setMatcher] = useState<HookMatcher>("bash");
  const [interpreter, setInterpreter] = useState<ScriptDraft["interpreter"]>(
    hook?.script && hook.script.interpreter !== "direct" ? hook.script.interpreter : "sh");
  const [path, setPath] = useState(hook?.script?.path ?? "");
  const tools = trigger === "PreToolUse" || trigger === "PostToolUse";
  const script = { interpreter, path };
  const change: HookMutation = hook ? { action: "change", id: hook.id, script }
    : { action: "add", trigger, matcher: tools ? matcher : "any", script };
  return (
    <ReviewEdit id={id} edit={{ operation: "hook", ...target, change }} label={hook ? "Change script" : "Add hook"}>
      <p className="font-medium text-sm">{layerName[target.layer]} · Claude Code</p>
      {!hook && <>
        <label className="text-sm block">Trigger
          <select value={trigger} className={fieldStyle} onChange={e => setTrigger(e.target.value as HookTrigger)}>
            {["PreToolUse", "PostToolUse", "SessionStart", "Stop"].map(t => <option key={t}>{t}</option>)}
          </select>
        </label>
        {tools && <label className="text-sm block">Tool matcher
          <select value={matcher} className={fieldStyle} onChange={e => setMatcher(e.target.value as HookMatcher)}>
            {Object.entries(matchers).filter(([k]) => k !== "custom").map(([k, name]) => <option value={k} key={k}>{name}</option>)}
          </select>
        </label>}
      </>}
      <label className="text-sm block">Interpreter
        <select value={interpreter} className={fieldStyle} onChange={e => setInterpreter(e.target.value as ScriptDraft["interpreter"])}>
          {["sh", "bash", "python3", "node"].map(n => <option key={n}>{n}</option>)}
        </select>
      </label>
      <label className="text-sm block">Project script
        <Input className="mt-1.5" placeholder="scripts/check.sh" value={path} maxLength={180} onChange={e => setPath(e.target.value)} />
      </label>
      <p className="text-xs text-ink-muted">Use an existing file relative to this project. Shell arguments and links are unsupported. The saved command uses the Claude project directory.</p>
    </ReviewEdit>
  );
}

function SourceCard({ id, source, editable }: { id: string; source: HookSource; editable: boolean }) {
  const target: Destination | null = editable && source.runtime === "claude-code" &&
    source.layer !== "user" && source.revision && source.status === "parsed" && !source.truncated && !source.gaps
    ? { layer: source.layer, revision: source.revision } : null;
  return (
    <Card className="p-0 divide-y divide-line">
      <div className="flex flex-wrap gap-3 items-center justify-between p-4">
        <div className="space-y-2 min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="font-medium text-sm">{runtimeName[source.runtime]} · {layerName[source.layer]}</h3>
            {source.status === "parsed"
              ? <Badge>{source.hooks.length} {source.hooks.length === 1 ? "handler" : "handlers"}</Badge>
              : <Badge variant={source.status === "missing" ? "default" : "warning"}>{source.status}</Badge>}
          </div>
          <code className="text-xs block text-ink-muted [overflow-wrap:anywhere]">{source.path}</code>
        </div>
        {target && <EditScript id={id} target={target} />}
      </div>
      {(source.gaps > 0 || source.truncated) && <p className="px-4 py-3 text-xs text-warning">
        Incomplete coverage · {source.gaps} invalid groups or handlers {source.truncated && "· scan limit reached"}
      </p>}
      {source.hooks.map(hook => (
        <div key={hook.id} className="p-4 space-y-3">
          <div className="flex gap-2 items-center flex-wrap text-sm">
            <Terminal size={15} className="text-ink-muted" />
            <span className="font-medium">{hook.trigger}</span>
            <Badge>{hook.handler}</Badge>
            {hook.matcher !== "any" && <Badge>{matchers[hook.matcher]}</Badge>}
            {hook.conditional && <Badge>Condition · {hook.conditionTool ? matchers[hook.conditionTool] : "pattern hidden"}</Badge>}
            {hook.unrecognized && <Badge variant="warning">Unrecognized syntax</Badge>}
          </div>
          <p className="text-xs text-ink-muted">
            {descriptions[hook.trigger] ?? "Trigger behavior unverified"} · Working directory {hook.customDirectory ? "has an unsupported declaration" : "depends on the runtime"}.
          </p>
          {hook.script
            ? <div className="rounded-lg bg-base px-3 py-2 text-xs space-y-2">
              <div className="flex gap-2 items-center flex-wrap">
                <code className="[overflow-wrap:anywhere]">{hook.script.interpreter} · {hook.script.path}</code>
                <Badge variant={hook.script.status === "present" ? "default" : "warning"}>
                  {hook.script.status === "missing" ? "Missing in project" : hook.script.status === "unreadable" ? "Unsafe or unreadable" : "File present"}
                </Badge>
              </div>
              <p className="text-ink-muted">{baseNames[hook.script.base]} · Checked relative to this project</p>
            </div>
            : <p className="text-xs text-ink-muted">Handler details hidden · No verified local script reference</p>}
          <div className="flex gap-2 flex-wrap items-center">
            <code className="text-xs text-ink-muted mr-auto">#{hook.revision.slice(0, 12)}</code>
            {target && hook.editable && <>
              <EditScript id={id} target={target} hook={hook} />
              <ReviewEdit id={id} label="Remove hook" edit={{ operation: "hook", ...target, change: { action: "remove", id: hook.id } }} />
            </>}
          </div>
        </div>
      ))}
    </Card>
  );
}

export function ProjectHooks({ id }: { id: string }) {
  const hooks = useQuery({ queryKey: ["agentbase", id, "hooks"], queryFn: () => api.projectHooks(id), retry: false });
  const settings = useQuery({ queryKey: ["agentbase", id, "settings"], queryFn: () => api.projectSettings(id), retry: false });
  if (hooks.isError) return (
    <Card role="alert" className="flex flex-wrap items-center gap-4 text-sm">
      Hooks unavailable. <Button variant="secondary" size="sm" onClick={() => hooks.refetch()}>Retry hooks</Button>
    </Card>
  );
  if (!hooks.data) return <p role="status">Inspecting hook files…</p>;
  const toggle = settings.data?.resolutions.find(r => r.key === "disableAllHooks");
  const sources = [...hooks.data.sources].sort((a, b) =>
    Number(b.hooks.length > 0) - Number(a.hooks.length > 0) || Number(a.status === "missing") - Number(b.status === "missing"));
  return (
    <div className="space-y-4">
      <div className="space-y-2 max-w-3xl">
        <h2 className="font-semibold">Hooks</h2>
        <p className="text-sm text-ink-muted">This scan reads default Claude Code settings and standalone Codex hook files.
          It never runs a handler. Managed settings, plugins, custom roots, trust and runtime loading are unknown.</p>
        <p className="text-xs text-ink-muted">Observed {timeText(hooks.data.observedAt)}</p>
      </div>
      <Card className="text-sm space-y-2">
        <h3 className="font-medium">Claude Code · disableAllHooks {toggle?.value == null ? "unset or unknown" : String(toggle.value)}</h3>
        <p className="text-ink-muted">This switch applies across non-managed hooks and can affect the status line and file suggestions. Managed hooks may still run.</p>
        <Link className="text-accent font-medium hover:underline" to={`/projects/${id}?view=settings`}>Manage switch and recovery copies</Link>
      </Card>
      {!sources.some(s => s.hooks.length) && <p className="text-sm text-ink-muted">No readable hook declarations found.</p>}
      {sources.map(s => <SourceCard key={s.path} id={id} source={s} editable={settings.data?.editable ?? false} />)}
    </div>
  );
}
