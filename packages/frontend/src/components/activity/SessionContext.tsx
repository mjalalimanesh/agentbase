import { Link } from "react-router-dom";
import { sourceName, timeText, type SessionState } from "@/lib/activity";

export function SessionContext({ current, sessions, resetFilters }: {
  current: SessionState; sessions: SessionState[]; resetFilters: () => void;
}) {
  const { session, origin, source } = current;
  const tree = origin?.worktreeId ?? session.workspace.worktreeId;
  const label = (value?: string | null) => value ? "#" + value.slice(0, 10) : "unknown";
  const hook = source === "claudeHook";
  const linked = (s: SessionState) => !s.conflict && s.hasStart && s.source === source;
  const parent = linked(current) && sessions.find(s => linked(s) && s.session.id === session.parentId);
  const children = hook && linked(current) ? sessions.filter(s => linked(s) && s.session.parentId === session.id) : [];
  return (
    <div className="text-xs text-ink-muted space-y-2 leading-relaxed">
      <p>Last evidence {timeText(current.lastAt)} · {sourceName[source]}</p>
      <p>Worktree {label(tree)}{origin && " · Branch " + label(origin.branch)}</p>
      {origin && !hook && <p>{origin.process
        ? "Linux environment " + label(origin.process.environment) + " · Process " + label(origin.process.id)
        : "Process and environment unknown"}</p>}
      {origin && <p>Checkout observed at the latest recorded start.
        {origin.process && " The selected process shared this project directory and pipe. Its role is unverified."}</p>}
      {hook && <p>Hook deliveries appear in local receipt order. Some events may be missing or repeated.</p>}
      {!current.hasStart && <p className="text-warning">No start event retained. Earlier activity is unknown.</p>}
      {parent ? <p><Link className="text-accent underline" onClick={resetFilters}
        to={"?view=activity&session=" + parent.session.id}>Containing session {label(parent.session.id)}</Link></p>
        : session.parentId && <p className="text-warning">Containing session unresolved.</p>}
      {children.length > 0 && <details>
        <summary className="cursor-pointer text-ink">Reported subagents · {children.length}</summary>
        <ul className="flex flex-wrap gap-2 pt-2">
          {children.map(s => <li key={s.session.id}><Link className="text-accent underline" onClick={resetFilters}
            to={"?view=activity&session=" + s.session.id}>Subagent {label(s.session.id)} · {s.status}</Link></li>)}
        </ul>
      </details>}
    </div>
  );
}
