import { ArrowUpRight, CircleAlert, Radio } from "lucide-react";
import { Link } from "react-router-dom";
import { commandLabel, kindName, runtimeName, timeText, type OverviewSession, type SessionState } from "@/lib/activity";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";

export function SessionBadge({ state }: { state: SessionState }) {
  const variant = {
    running: "accent", waiting: "warning", unknown: "warning", failed: "danger", idle: "default", completed: "success",
  } as const;
  return <Badge variant={variant[state.status]} className="capitalize">{state.status}</Badge>;
}

export function SessionRow({ id, name, state, selected }: {
  id: string; name?: string; state: SessionState; selected?: boolean;
}) {
  const session = state.session;
  return (
    <Link to={`/projects/${id}?view=activity&session=${session.id}`}
      aria-current={selected ? "true" : undefined}
      className={cn("group flex flex-wrap gap-3 items-center p-4 hover:bg-raised/70 transition-colors",
        selected && "bg-accent/5 border-l-2 border-accent")}>
      <div className="flex-1 min-w-36 space-y-1.5">
        <div className="flex flex-wrap gap-2 items-center">
          {state.status === "running" && <Radio size={15} className="text-accent" />}
          <span className="text-sm font-medium">{runtimeName[session.runtime]}</span>
          {name && <span className="text-sm text-ink-muted [overflow-wrap:anywhere]">· {name}</span>}
          <SessionBadge state={state} />
        </div>
        <div className="flex flex-wrap gap-x-2 gap-y-1 items-center text-xs text-ink-muted">
          <code>#{session.id.slice(0, 8)}</code>
          {state.source === "claudeHook" && <span>{session.parentId ? "Subagent hook" : "Session hook"}</span>}
          <span>{state.events} {state.events === 1 ? "event" : "events"}</span>
          {!!state.failedTools && <span className="text-danger">{state.failedTools} failed {state.failedTools === 1 ? "tool" : "tools"}</span>}
          {!!state.errors && <span className="text-danger">{state.errors} runtime {state.errors === 1 ? "error" : "errors"}</span>}
          {state.conflict && <span>Conflicting records</span>}
          {state.stale && <span>Stale evidence</span>}
          {state.disconnected && <span>Disconnected</span>}
          {!!state.gaps && <span className="flex items-center gap-1"><CircleAlert size={12} />{state.gaps} {state.gaps === 1 ? "gap" : "gaps"}</span>}
        </div>
      </div>
      <div className="flex items-center gap-2 text-xs text-ink-muted">
        <time dateTime={new Date(state.lastAt).toISOString()}>{timeText(state.lastAt)}</time>
        <ArrowUpRight className="group-hover:text-accent" size={15} />
      </div>
    </Link>
  );
}

export function HomeRow({ id, name, state }: { id: string; name: string; state: OverviewSession }) {
  const { action } = state;
  const focus = (evidence: string) => "/projects/" + id + "?view=activity&session=" + state.session.id + "&event=" + evidence;
  return (
    <article>
      <SessionRow id={id} name={name} state={state} />
      {action && <div className="flex flex-wrap gap-x-3 gap-y-2 px-4 pb-4 text-xs items-baseline">
        <Link className="flex flex-wrap gap-x-2 gap-y-1 items-center hover:underline" to={focus(action.evidence)}>
          <span className="text-ink-muted">{action.kind === "permissionRequest" ? "Last request" : "Last action"} · #{action.sequence}</span>
          <span className="font-medium">{kindName[action.kind]}</span>
          {action.tool && <span className="capitalize">{action.tool}</span>}
          {action.command && <span>{commandLabel[action.command]}</span>}
          {action.kind !== "error" && action.outcome !== "unknown" && <span className={action.outcome === "succeeded" ? "text-success" : "text-danger"}>{action.outcome}</span>}
          {action.exitCode !== null && <span>exit {action.exitCode}</span>}
          <ArrowUpRight size={13} className="text-accent" />
        </Link>
        {action.commandSource && <Link className="text-accent hover:underline" to={focus(action.commandSource)}>From tool call</Link>}
        {action.receivedAt !== state.lastAt && <time className="text-ink-muted" dateTime={new Date(action.receivedAt).toISOString()}>
          {timeText(action.receivedAt)}
        </time>}
      </div>}
    </article>
  );
}
