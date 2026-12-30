import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import { Check, ChevronRight, Search } from "lucide-react";
import { commandLabel, kindName, runtimeName, timeText, type Indicator } from "@/lib/activity";
import { layerName } from "@/lib/agentbase";
import { categories, severity, states, type Citation, type Decision, type Group } from "@/lib/inbox";
import { guidance } from "@/lib/health";
import { describe } from "@/components/inbox/guidance";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";

const flags: Record<Indicator, string> = {
  credentialPattern: "Credential pattern", sensitivePath: "Sensitive path", outboundOption: "Transfer option",
  recursiveRemoval: "Recursive flag", privilegeRequest: "Elevation", policyFile: "Policy file",
};
const link = "text-accent underline-offset-2 hover:underline";
const short = (s: string) => s.slice(0, 10);
type ExceptionTime = Extract<Decision, { mode: "except" }>["duration"];
const periods = { hour: "1 hour", day: "24 hours", week: "7 days" } as const;

function Evidence({ step, session, label }: { step: Citation; session: string; label: string }) {
  const timeline = "?view=activity&session=" + session;
  return <div className="space-y-1.5">
    <div className="flex flex-wrap gap-x-2 gap-y-1 items-center">
      <Link className={link} to={timeline + "&event=" + step.evidence}>{label} #{step.sequence} · {kindName[step.kind]}</Link>
      {step.tool && <span>{step.tool}{step.command && " · " + commandLabel[step.command]}</span>}
      {step.kind !== "toolStarted" && <span>{step.outcome}</span>}
      {["failed", "denied"].includes(step.outcome) &&
        <Link className={link} to={timeline + "&investigate=1&focus=" + step.evidence}>Investigate step</Link>}
    </div>
    <p className="text-ink-muted">{timeText(step.receivedAt)} · {step.source} · <code>#{short(step.evidence)}</code></p>
    {!!step.indicators.length && <p>{step.indicators.map(i => flags[i]).join(" · ")}</p>}
    {step.conflict && <p className="text-warning">Conflicting records. Check the original stream.</p>}
    {step.snapshotId && step.snapshotAt != null ?
      <p><Link className={link} to={"?view=history&from=" + step.snapshotId}>Snapshot #{step.snapshotId}</Link>
        {" · "}observed {timeText(step.snapshotAt)} · loading unknown</p>
      : <p className="text-ink-muted">No earlier snapshot linked.</p>}
  </div>;
}

function Actions({ group, issue, busy, act }: { group: Group; issue: string; busy: boolean; act: (d: Decision) => void }) {
  const [period, choose] = useState<ExceptionTime>("hour");
  const [pending, setPending] = useState<string>();
  const { state, expiresAt } = group.review;
  return <div className="space-y-3">
    <fieldset disabled={busy} className="flex flex-wrap items-center gap-2">
      {state !== "acknowledged" && <Button size="sm" variant="secondary" onClick={() => act({ mode: "acknowledge" })}>
        <Check size={14} />Acknowledge
      </Button>}
      {state !== "investigating" && <Button size="sm" variant="secondary" onClick={() => act({ mode: "investigate" })}>
        <Search size={13} />Mark investigating
      </Button>}
      {state !== "open" && <Button size="sm" variant="ghost" onClick={() => act({ mode: "open" })}>Reopen</Button>}
      {group.category === "security" && state !== "exception" && <div className="flex flex-wrap items-center gap-2">
        <select className="text-xs py-2 px-2 rounded-lg bg-base border border-line" aria-label="Exception duration" value={period}
          onChange={e => choose(e.target.value as ExceptionTime)}>
          {Object.entries(periods).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
        </select>
        <Button variant="ghost" size="sm" onClick={() => setPending(group.stamp)}>Add exception</Button>
      </div>}
    </fieldset>
    <p className="text-xs text-ink-muted">{expiresAt ? states[state] + " until " + timeText(expiresAt) + ". " : ""}
      Acknowledgements reopen on new evidence. Review decisions stay here for up to seven days.</p>
    <ConfirmDialog open={!!pending} onOpenChange={v => { if (!v) setPending(undefined); }} title="Pause this security finding?"
      description={pending === group.stamp ?
        issue + " · " + periods[period] + ". This hides matching alerts from the active list in this project for the same " +
          (group.session ? "session, tool and snapshot." : group.history ? "runtime, change type and snapshot pair." : "declaration and revision.") +
          " Evidence stays available. Runtime permissions stay unchanged." :
        "The finding changed. Recheck the new evidence first."}
      confirmLabel={pending === group.stamp ? "Save exception" : "Back to review"} confirmVariant="primary"
      onConfirm={() => { setPending(undefined); if (pending === group.stamp) act({ mode: "except", duration: period }); }} />
  </div>;
}

export function Finding({ group, focused, busy, act }: {
  group: Group; focused: boolean; busy: boolean; act: (d: Decision) => void;
}) {
  const ref = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    if (!focused || !ref.current) return;
    ref.current.open = true;
    ref.current.scrollIntoView({ block: "nearest" });
  }, [focused]);
  const { title, impact, limits, response } = describe(group);
  const { issue, session, review, history } = group;
  return <details ref={ref} className="group [overflow-wrap:anywhere]">
    <summary className="cursor-pointer flex items-start gap-3 px-4 py-4 hover:bg-raised/50">
      <Badge variant={severity[group.severity]} className="capitalize">{group.severity}</Badge>
      <span className="min-w-0 flex-1">
        <span className="block font-medium text-sm">{title}{group.count > 1 && " × " + group.count}</span>
        <span className="block text-xs text-ink-muted mt-1">{group.runtime ? runtimeName[group.runtime] : "Project"} · {session
          ? "Session #" + short(session) : history ? "Saved changes" : "Current files"} · {timeText(group.latestAt)}</span>
        <span className="block text-xs text-ink-muted mt-1">{categories[group.category]} · {states[review.state]}
          {group.experimental && " · Experimental"}</span>
      </span>
      <ChevronRight className="text-ink-muted shrink-0 mt-1 group-open:rotate-90" size={16} />
    </summary>
    <div className="text-sm space-y-4 px-4 pb-5">
      <div className="space-y-1.5 leading-relaxed">
        <p>{impact}</p>
        <p className="text-ink-muted"><span className="capitalize">{group.confidence}</span> confidence · {limits}</p>
        <p className="border-l-2 border-accent pl-3">{response}</p>
      </div>
      {issue && <div className="space-y-1 text-xs">
        <p className="font-medium">{session ? "Recorded finding" : "Current declaration"} · {guidance[issue.check][0]}</p>
        <p>{layerName[issue.layer]} · {issue.family} · reference #{short(issue.reference)}
          {issue.revision && " · revision " + short(issue.revision)}</p>
        {!session && <Link className={link} to={"?view=health&finding=" + issue.reference + "&check=" + issue.check}>Review current source</Link>}
      </div>}
      {history && <div className="text-xs p-3 rounded-lg bg-base border border-line space-y-2">
        <h4 className="font-medium">Snapshot #{history.before} → #{history.after}</h4>
        <p className="text-ink-muted">{timeText(history.beforeAt)} → {timeText(history.afterAt)}</p>
        {history.partial && <p className="text-warning">Partial comparison. Some declarations could not be checked.</p>}
        <p>Source references · {history.references.map(id => "#" + short(id)).join(", ")}
          {history.count > history.references.length && " and " + (history.count - history.references.length) + " more"}</p>
        <div className="flex gap-4 flex-wrap">
          <Link className={link} to={"?view=history&from=" + history.before + "&to=" + history.after}>Compare saved changes</Link>
          <Link className={link} to={group.rule === "hookChange" ? "?view=hooks" : "?view=health#configured-access"}>Check current configuration</Link>
        </div>
      </div>}
      {session && <div className="space-y-2">
        <h4 className="flex flex-wrap gap-2 justify-between text-xs font-medium">
          <span>Evidence · {group.examples.length} of {group.count} {group.count === 1 ? "occurrence" : "occurrences"}</span>
          <Link className={link} to={"?view=activity&session=" + session}>Open session</Link>
        </h4>
        {group.examples.slice().reverse().map(({ event, related, result }) =>
          <div key={event.id} className="text-xs space-y-3 p-3 bg-base rounded-lg border border-line">
            {related && <Evidence step={related} session={session} label="Related step" />}
            <Evidence step={event} session={session} label="Event" />
            {result && <Evidence step={result} session={session} label="Result" />}
          </div>)}
      </div>}
      <Actions group={group} issue={title} busy={busy} act={act} />
    </div>
  </details>;
}
