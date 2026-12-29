import { useState } from "react";
import { Link } from "react-router-dom";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { kindName, timeText, type ActivityEntry, type SessionState } from "@/lib/activity";
import { SessionBadge } from "@/components/activity/SessionRow";
import { cn } from "@/lib/utils";

function EventRow({ item, id }: { item: ActivityEntry; id: string }) {
  const { event: e, snapshotId, snapshotAt } = item;
  const failed = e.outcome === "failed" || e.outcome === "denied";
  return (
    <li className="relative border-l border-line pl-5 ml-1 pb-5 last:pb-0 last:border-transparent">
      <div className={cn("absolute -left-1.5 top-1.5 size-3 rounded-full ring-4 ring-surface",
        failed ? "bg-danger" : e.outcome === "succeeded" ? "bg-success" :
          ["gap", "disconnected"].includes(e.kind) ? "bg-warning" : "bg-ink-dim")} />
      <details className="text-sm">
        <summary className="cursor-pointer">
          <span className="inline-flex items-center flex-wrap gap-2">
            <span className="font-medium">{kindName[e.kind]}</span>
            {e.tool && <span className="capitalize">{e.tool}</span>}
            {(e.outcome !== "unknown" || ["ended", "toolResult", "fileChange"].includes(e.kind)) &&
              <Badge variant={failed ? "danger" : e.outcome === "succeeded" ? "success" : "warning"}>{e.outcome}</Badge>}
            {e.exitCode !== null && <span className="font-mono text-xs">exit {e.exitCode}</span>}
            {item.conflict && <Badge variant="warning">Conflicting evidence</Badge>}
          </span>
          <span className="block text-xs text-ink-muted mt-1">#{e.sequence} · Received {timeText(e.receivedAt)}
            {e.durationMs != null && " · " + e.durationMs.toLocaleString() + " ms"}</span>
        </summary>
        <div className="space-y-1.5 text-xs text-ink-muted border-l-2 border-line pl-3 mt-3 [overflow-wrap:anywhere]">
          <p>Evidence <code>{e.evidence.slice(0, 16)}</code> · {e.source === "codexJson" ? "Codex JSON" : "Claude stream JSON"}</p>
          <p>Source time {e.sourceAt == null ? "unknown" : timeText(e.sourceAt)}</p>
          {e.invocationId && <p>Tool invocation <code>{e.invocationId.slice(0, 12)}</code></p>}
          {e.usage && <p>Input tokens {e.usage.inputTokens ?? "unknown"} · Output tokens {e.usage.outputTokens ?? "unknown"}
            {e.usage.cachedTokens != null && " · Cached " + e.usage.cachedTokens}
            {e.usage.costMicrosUsd != null && " · Reported USD " + e.usage.costMicrosUsd / 1e6}</p>}
          {snapshotId && snapshotAt != null
            ? <p><Link className="underline text-ink" to={`/projects/${id}?view=history&from=${snapshotId}`}>Snapshot #{snapshotId}</Link> observed {timeText(snapshotAt)}. Runtime use unknown.</p>
            : <p>No earlier saved snapshot linked.</p>}
        </div>
      </details>
    </li>
  );
}

export function Timeline({ id, session, entries }: { id: string; session: SessionState; entries: ActivityEntry[] }) {
  const [limit, setLimit] = useState(50);
  const { workspace, id: sessionId } = session.session;
  return (
    <section aria-label="Timeline" className="space-y-4">
      <div className="flex items-center flex-wrap gap-2">
        <h3 className="text-sm font-semibold">Timeline · #{sessionId.slice(0, 8)}</h3>
        <SessionBadge state={session} />
      </div>
      <p className="text-xs text-ink-muted">
        Last evidence {timeText(session.lastAt)} · {workspace.worktreeId ? "Worktree #" + workspace.worktreeId.slice(0, 10) : "Worktree unknown"}
      </p>
      {(session.stale || session.gaps > 0 || session.disconnected || session.conflict) && (
        <div className="border-l-2 border-warning pl-3 text-sm text-ink-muted">
          {session.stale && <p>No fresh evidence for this unfinished session.</p>}
          {session.disconnected && <p>Collection ended before the runtime reported a result.</p>}
          {session.gaps > 0 && <p>Missing or unreadable evidence · {session.gaps} gaps</p>}
          {session.conflict && <p>Conflicting records share a sequence number. Review this session manually.</p>}
        </div>
      )}
      <ol>
        {entries.slice(0, limit).map(item => <EventRow key={item.id} id={id} item={item} />)}
      </ol>
      {entries.length > limit && <Button size="sm" variant="secondary" onClick={() => setLimit(n => n + 50)}>More events</Button>}
    </section>
  );
}
