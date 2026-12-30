import { useEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { GitCompareArrows } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { commandLabel, kindName, sourceName, timeText, type ActivityEntry, type SessionState } from "@/lib/activity";
import { SessionContext } from "@/components/activity/SessionContext";
import { SessionBadge } from "@/components/activity/SessionRow";
import { cn } from "@/lib/utils";

function EventRow({ item, id, focused }: { item: ActivityEntry; id: string; focused: boolean }) {
  const { event: e, snapshotId, snapshotAt } = item;
  const failed = e.outcome === "failed" || e.outcome === "denied";
  const details = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    if (!focused || !details.current) return;
    details.current.open = true;
    details.current.scrollIntoView({ block: "center" });
  }, [focused]);
  return (
    <li className="relative border-l border-line pl-5 ml-1 pb-5 last:pb-0 last:border-transparent">
      <div className={cn("absolute -left-1.5 top-1.5 size-3 rounded-full ring-4 ring-surface",
        failed ? "bg-danger" : e.outcome === "succeeded" ? "bg-success" :
          ["gap", "disconnected"].includes(e.kind) ? "bg-warning" : "bg-ink-dim")} />
      <details ref={details} className={cn("text-sm", focused && "bg-accent/5 p-2 rounded-md")}>
        <summary className="cursor-pointer">
          <span className="inline-flex items-center flex-wrap gap-2">
            <span className="font-medium">{kindName[e.kind]}</span>
            {e.tool && <span className="capitalize">{e.tool}</span>}
            {e.context?.command && <span>{commandLabel[e.context.command]}</span>}
            {(e.outcome !== "unknown" || ["ended", "toolResult", "fileChange"].includes(e.kind)) &&
              <Badge variant={failed ? "danger" : e.outcome === "succeeded" ? "success" : "warning"}>{e.outcome}</Badge>}
            {e.exitCode !== null && <span className="font-mono text-xs">exit {e.exitCode}</span>}
            {item.conflict && <Badge variant="warning">Conflicting evidence</Badge>}
          </span>
          <span className="block text-xs text-ink-muted mt-1">#{e.sequence} · Received {timeText(e.receivedAt)}
            {e.durationMs != null && " · " + e.durationMs.toLocaleString() + " ms"}</span>
        </summary>
        <div className="space-y-1.5 text-xs text-ink-muted border-l-2 border-line pl-3 mt-3 [overflow-wrap:anywhere]">
          <p>Evidence <code>{e.evidence.slice(0, 16)}</code> · {sourceName[e.source]}</p>
          <p>Source time {e.sourceAt == null ? "unknown" : timeText(e.sourceAt)}</p>
          {failed && !item.conflict && <Link className="inline-block text-accent underline"
            to={"?view=activity&session=" + e.session.id + "&investigate=1&focus=" + e.evidence}>Investigate this step</Link>}
          {e.kind === "permissionRequest" && <p>The provider requested permission. No call ID, decision or execution was observed in this event.</p>}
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

export function Timeline({ id, session, entries, sessions, resetFilters }: {
  id: string; session: SessionState; entries: ActivityEntry[]; sessions: SessionState[]; resetFilters: () => void;
}) {
  const [limit, setLimit] = useState(50);
  const [params] = useSearchParams();
  const eventId = params.get("event");
  const focused = entries.findIndex(e => e.event.evidence === eventId);
  const shown = Math.max(limit, focused + 1);
  const { id: sessionId } = session.session;
  return (
    <section aria-label="Timeline" className="space-y-4">
      <div className="flex items-center flex-wrap gap-2">
        <h3 className="text-sm font-semibold">Timeline · #{sessionId.slice(0, 8)}</h3>
        <SessionBadge state={session} />
        {!session.conflict && (session.status === "failed" || session.failedTools > 0 || session.errors > 0) &&
          <Link className="flex items-center gap-1.5 text-sm font-medium text-accent ml-auto hover:underline"
            to={"?view=activity&session=" + sessionId + "&investigate=1"}>
            <GitCompareArrows size={15} /> What changed?
          </Link>}
      </div>
      <SessionContext current={session} sessions={sessions} resetFilters={resetFilters} />
      {(session.stale || session.gaps > 0 || session.disconnected || session.conflict) && (
        <div className="border-l-2 border-warning pl-3 text-sm text-ink-muted">
          {session.stale && <p>No fresh evidence for this unfinished session.</p>}
          {session.disconnected && <p>Collection ended before the runtime reported a result.</p>}
          {session.gaps > 0 && <p>Missing or unreadable evidence · {session.gaps} gaps</p>}
          {session.conflict && <p>Conflicting records share a sequence number. Review this session manually.</p>}
        </div>
      )}
      {eventId && focused === -1 && <p className="text-sm text-warning">This event is unavailable or filtered out.</p>}
      <ol>
        {entries.slice(0, shown).map(item => <EventRow key={item.id} id={id} item={item} focused={item.event.evidence === eventId} />)}
      </ol>
      {entries.length > shown && <Button size="sm" variant="secondary" onClick={() => setLimit(shown + 50)}>More events</Button>}
    </section>
  );
}
