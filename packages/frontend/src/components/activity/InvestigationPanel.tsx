import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link, useSearchParams } from "react-router-dom";
import { ArrowLeft, ArrowUpRight, Download, GitCompareArrows } from "lucide-react";
import { api } from "@/lib/api";
import { commandLabel, kindName, runtimeName, timeText, type Activity, type Investigation, type Run } from "@/lib/activity";
import { cn } from "@/lib/utils";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Differences } from "@/components/projects/ProjectHistory";

const explanation = {
  denied: ["The runtime reported a denial", "Check the permission rules for this tool, launch flags and any managed policy. The record does not identify the rule responsible."],
  nonZeroExit: ["A tool reported a nonzero exit", "An exit code can come from a wrapper, sandbox, program or dependency. Verify which component returned it."],
  failedTool: ["A tool reported failure", "Check availability, inputs and permissions. The result alone does not establish which condition failed."],
  failedRun: ["The run ended in failure", "The terminal record gives no specific cause. Look for earlier tool failures or missing events."],
  error: ["The runtime reported an error", "An error can be recoverable. Check the terminal result and any subsequent evidence."],
};
const alignment = {
  sameCategory: "The selected tools share a command category.",
  sameTool: "Only the tool class matched.",
  endOnly: "The baseline uses its terminal result. No corresponding successful tool result was found.",
};
const timeline = (id: string, event?: string) =>
  "?view=activity&session=" + id + (event ? "&event=" + event : "");
const linkStyle = "text-accent hover:underline inline-flex gap-1 items-center";
const selectStyle = "block mt-2 rounded-lg border border-line bg-base text-ink px-3 py-2 w-full min-w-0 text-sm";

function RunCard({ run, baseline = false, project, worktree }: {
  run: Run; baseline?: boolean; project?: string; worktree?: string;
}) {
  const prefix = project ? "/projects/" + encodeURIComponent(project) : "";
  const step = run.steps[run.focusIndex];
  const name = baseline ? "Successful baseline" : "Selected run";
  return (
    <Card className="space-y-3 min-w-0 [overflow-wrap:anywhere] text-sm">
      <div className="flex gap-3 items-center justify-between flex-wrap">
        <h3 className="font-semibold">{name}</h3>
        <Badge variant={run.status === "completed" ? "success" : run.status === "failed" ? "danger" : "warning"} className="capitalize">{run.status}</Badge>
      </div>
      <div>
        {worktree && <p className="text-xs text-ink-muted mb-2">Worktree #{worktree.slice(0, 12)}</p>}
        <Link to={prefix + timeline(run.id)} className={linkStyle}>{runtimeName[run.runtime]} · #{run.id.slice(0, 10)} <ArrowUpRight size={13} /></Link>
        <p className="text-xs mt-1 text-ink-muted">Events {run.steps.length} · Failed tools {run.failedTools} · Errors {run.errors} · Gaps {run.gaps}</p>
      </div>
      <div className={cn("border-l-2 pl-3 space-y-1", baseline ? "border-success" : "border-danger")}>
        <p className="font-medium">{kindName[step.kind]}{step.tool && " · " + step.tool}
          {step.command && " · " + commandLabel[step.command]}</p>
        <p>{step.outcome}{step.exitCode !== null && " · exit " + step.exitCode}</p>
        <Link className={cn(linkStyle, "text-xs")} to={prefix + timeline(run.id, step.evidence)}>Event #{step.sequence} · {step.evidence.slice(0, 10)} <ArrowUpRight size={12} /></Link>
        <p className="text-xs text-ink-muted">Received {timeText(step.receivedAt)}</p>
      </div>
      <div className="text-xs text-ink-muted space-y-1">
        {step.snapshotId && step.snapshotAt !== null
          ? <p><Link className={linkStyle} to={prefix + "?view=history&from=" + step.snapshotId}>Snapshot #{step.snapshotId}</Link> · observed {timeText(step.snapshotAt)}</p>
          : <p>No retained snapshot at this event.</p>}
        {run.snapshots > 1 && <p>{run.snapshots} different snapshots are linked across this run.</p>}
        {!!run.gaps && <p className="text-warning">Missing or unreadable evidence. The sequence is incomplete.</p>}
      </div>
    </Card>
  );
}

function Reconstruction({ run }: { run: Run }) {
  const [more, setMore] = useState(false);
  const start = more ? 0 : Math.max(0, run.focusIndex - 4);
  const steps = run.steps.slice(start, run.focusIndex + 1);
  return (
    <Card className="space-y-3 text-sm">
      <h3 className="font-semibold">Steps leading to the failure</h3>
      <p className="text-xs text-ink-muted">Source sequence determines order. Only a matching invocation ID links a call and result.</p>
      {start > 0 && <Button variant="ghost" size="sm" onClick={() => setMore(true)}>Show {start} earlier events</Button>}
      <ol className="space-y-2 max-h-80 overflow-auto">
        {steps.map((s, i) => (
          <li key={s.evidence} className="space-y-1">
            {s.sequence > (run.steps[start + i - 1]?.sequence ?? 0) + 1 &&
              <p className="border-l-2 border-warning pl-3 text-xs text-ink-muted">Missing sequence positions</p>}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <Link className={linkStyle} to={timeline(run.id, s.evidence)}>#{s.sequence} · {kindName[s.kind]}{s.tool && " · " + s.tool}</Link>
              <span className="text-xs text-ink-muted">{s.command && commandLabel[s.command] + " · "}{s.outcome !== "unknown" && s.outcome + " · "}{timeText(s.receivedAt)}</span>
            </div>
            {s.invocationStart && <Link to={timeline(run.id, s.invocationStart)} className="text-xs text-ink-muted underline">Linked tool call · {s.invocationStart.slice(0, 10)}</Link>}
          </li>
        ))}
      </ol>
      {run.steps.length > run.focusIndex + 1 && <p className="text-xs text-ink-muted">More evidence follows this step. <Link className={linkStyle} to={timeline(run.id)}>Open full timeline</Link></p>}
      <div className="text-xs text-ink-muted space-y-1">
        {run.parent && <p><Link to={timeline(run.parent)} className={linkStyle}>Recorded parent · #{run.parent.slice(0, 10)}</Link></p>}
        {run.children.map(id => <p key={id}><Link to={timeline(id)} className={linkStyle}>Linked session · #{id.slice(0, 10)}</Link></p>)}
        {run.unresolvedParent && <p>Parent link unresolved.</p>}
        {!run.parent && !run.children.length && <p>No verified dependent sessions in the retained evidence.</p>}
      </div>
    </Card>
  );
}

function download(report: Investigation) {
  const url = URL.createObjectURL(new Blob([report.summary], { type: "text/plain;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = "agentbase-investigation-" + report.subject.id.slice(0, 10) + ".txt";
  a.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function Results({ report, peer }: { report: Investigation; peer?: string }) {
  const { subject, baseline, comparison, worktrees } = report;
  const [headline, guidance] = explanation[report.lead];
  const from = baseline?.steps[baseline.focusIndex].snapshotId;
  const to = subject.steps[subject.focusIndex].snapshotId;
  return (
    <>
      <div className="border-l-2 border-warning pl-4 text-sm space-y-1">
        <h3 className="font-medium">{headline}</h3>
        <p className="text-ink-muted leading-relaxed">{guidance}</p>
        {subject.status === "completed" && <p>The run still completed. This is a step-level failure.</p>}
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <RunCard run={subject} worktree={worktrees?.subject} />
        {baseline ? <RunCard run={baseline} baseline project={peer} worktree={worktrees?.baseline} /> :
          <Card className="flex flex-col items-start justify-center gap-2 text-sm text-ink-muted">
            <GitCompareArrows size={20} />
            <p>Choose a successful run to compare tools, outcomes and observed configuration.</p>
          </Card>}
      </div>
      {report.alignment && <p className="text-xs text-ink-muted">{alignment[report.alignment]} Links between runs are inferred. The task, full command and arguments may differ.</p>}
      {baseline && (
        <section className="space-y-3">
          <div className="flex items-center justify-between flex-wrap gap-2">
            <h3 className="font-semibold text-sm">Configuration at the selected steps</h3>
            {!worktrees && from && to && from !== to && <Link className={cn(linkStyle, "text-xs")} to={"?view=history&from=" + from + "&to=" + to}>Open History <ArrowUpRight size={13} /></Link>}
          </div>
          {worktrees && <p className="text-sm text-ink-muted">These runs belong to linked Git checkouts. Each project numbers its own snapshots. The comparison uses repository-specific source IDs.</p>}
          {comparison ? <>
            <p className="text-sm text-ink-muted">A saved observation can predate the run. Runtime use is unknown. Changes may be unrelated to the failure.</p>
            {!worktrees && from === to && <p className="text-sm">Both events link to the same observation. Changes between them may be invisible.</p>}
            <Differences comparison={comparison} />
          </> : <p className="text-sm text-ink-muted">Comparison unavailable. {worktrees ? "Both events need worktree snapshots saved in the original checkouts." : "Both events need retained snapshots."} Saving a snapshot now cannot recover past settings.</p>}
        </section>
      )}
      <Reconstruction run={subject} />
      <Card className="space-y-3 text-sm">
        <h3 className="font-semibold">What remains unknown</h3>
        <p className="text-ink-muted">Check inputs, dependencies, environment and actual policy before assigning a cause. Verify any repair against a new run.</p>
        <div className="flex flex-wrap gap-4 text-xs">
          <Link className={linkStyle} to="?view=health">Check current access</Link>
          <Link className={linkStyle} to={"?view=settings&runtime=" + subject.runtime}>Inspect settings</Link>
        </div>
      </Card>
      <details className="space-y-3">
        <summary className="cursor-pointer font-medium text-sm">Review redacted summary</summary>
        <p className="text-xs text-ink-muted">Includes local ID prefixes, times, command categories and outcomes. Review before sharing. Exported files stay outside local retention.</p>
        <pre className="text-xs leading-relaxed bg-raised p-4 rounded-lg whitespace-pre-wrap [overflow-wrap:anywhere]">{report.summary}</pre>
        <Button variant="secondary" size="sm" onClick={() => download(report)}><Download size={14} />Download summary</Button>
      </details>
    </>
  );
}

export function InvestigationPanel({ id, subject, activity }: { id: string; subject: string; activity: Activity }) {
  const [params, setParams] = useSearchParams();
  const focus = params.get("focus") || undefined;
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.getProjects });
  const choices = [...new Map(projects.data?.projects.filter(p => p.id !== id).map(p => [p.id, p.name])).entries()];
  const [checked, setChecked] = useState("");
  const [selected, setSelected] = useState("");
  const [worktreeRun, setWorktreeRun] = useState("");
  const canLink = activity.consent.connections && !!activity.sessions.find(s => s.session.id === subject)?.origin?.checkoutId;
  const peer = canLink && checked && selected === checked ? checked : undefined;
  const baseline = peer ? worktreeRun || undefined : params.get("baseline") || undefined;
  const options = useQuery({
    queryKey: ["agentbase", id, "worktree-baselines", subject, peer],
    queryFn: () => api.worktreeBaselines(id, subject, peer!),
    enabled: !!peer, gcTime: 0, retry: false,
    refetchInterval: peer ? 6000 : false,
  });
  const local = activity.sessions.filter(s => s.session.id !== subject && s.status === "completed" &&
    !s.failedTools && !s.errors && !s.conflict).map(s => ({ id: s.session.id, runtime: s.session.runtime, lastAt: s.lastAt, gaps: s.gaps }));
  const completed = peer ? (options.isError ? [] : options.data ?? []) : local;
  const rows = activity.entries.filter(e => e.event.session.id === subject || e.event.session.id === baseline);
  const failures = rows.filter(r => r.event.session.id === subject && ["failed", "denied"].includes(r.event.outcome))
    .sort((a, b) => a.event.sequence - b.event.sequence);
  const signature = rows.map(e => [e.id, e.snapshotId, e.conflict]);
  const query = useQuery({
    queryKey: ["agentbase", id, "investigation", subject, peer, baseline, focus, signature],
    queryFn: () => peer && baseline ? api.investigateWorktree(id, subject, peer, baseline, focus) :
      api.investigate(id, subject, baseline, focus),
    retry: false, gcTime: 0,
    refetchInterval: peer && baseline ? 4000 : false,
  });
  const choose = (key: string, value: string) => {
    const next = new URLSearchParams(params);
    if (value) next.set(key, value);
    else next.delete(key);
    setParams(next, { replace: true });
  };
  return (
    <section className="space-y-5" aria-label="Investigation">
      <Link className={cn(linkStyle, "text-xs")} to={timeline(subject)}><ArrowLeft size={14} />Back to timeline</Link>
      <h2 className="text-lg font-semibold">What changed?</h2>
      {canLink && choices.length > 0 && <div className="space-y-2">
        <div className="flex flex-wrap items-end gap-3 text-xs text-ink-muted">
          <label className="min-w-0 w-full sm:w-72">Baseline project
            <select className={selectStyle} value={selected} onChange={e => {
              setSelected(e.target.value);
              setChecked("");
              setWorktreeRun("");
              choose("baseline", "");
            }}>
              <option value="">This project</option>
              {choices.map(([key, label]) => <option key={key} value={key}>{label} · #{key}</option>)}
            </select>
          </label>
          {selected && <Button size="sm" variant="secondary" disabled={!!peer && options.isFetching}
            onClick={() => {
              setWorktreeRun("");
              if (peer) void options.refetch();
              else setChecked(selected);
            }}>{peer && options.isFetching ? "Checking…" : peer ? "Refresh worktree" : "Check worktree"}</Button>}
        </div>
        <p className="text-xs text-ink-muted">{selected
          ? "Check Git links and list eligible sessions in this project. Both checkouts need additional context and must share a trusted parent directory."
          : "You can also compare with a successful run in another linked Git worktree."}</p>
        {peer && options.isError && <p role="alert" className="text-sm text-danger">Worktree unavailable. {options.error.message}</p>}
        {peer && options.isPending && <p role="status" className="text-sm text-ink-muted">Checking linked worktree…</p>}
      </div>}
      <div className="grid sm:grid-cols-2 gap-3 text-xs text-ink-muted">
        <label className="min-w-0">Failure to inspect
          <select className={selectStyle} value={focus ?? ""} onChange={e => choose("focus", e.target.value)}>
            <option value="">First failed tool, failed run or error</option>
            {failures.map(({ event: e }) => <option key={e.evidence} value={e.evidence}>#{e.sequence} · {kindName[e.kind]} · {e.tool && e.tool + " · "}{e.outcome}</option>)}
          </select>
        </label>
        <label className="min-w-0">Successful baseline
          <select className={selectStyle} value={baseline ?? ""} disabled={!!(canLink && selected && (!peer || !options.isSuccess))}
            onChange={e => peer ? setWorktreeRun(e.target.value) : choose("baseline", e.target.value)}>
            <option value="">No baseline selected</option>
            {completed.map(s => <option key={s.id} value={s.id}>{runtimeName[s.runtime]} · #{s.id.slice(0, 8)} · {timeText(s.lastAt)}{s.gaps ? " · gaps" : ""}</option>)}
          </select>
        </label>
      </div>
      {!completed.length && ((!selected || !canLink) || (peer && options.isSuccess)) && <p className="text-sm text-ink-muted">
        {peer ? "No eligible completed runs. Check that the comparison session started with checkout context under the current grant." :
          "A baseline needs a completed session with no reported runtime errors, failed tools or conflicting evidence."}
      </p>}
      {query.isError || (peer && baseline && options.isError) ? <Card role="alert" className="space-y-3 text-sm">
        <p>Could not reconstruct these steps. {query.error?.message ?? options.error?.message}</p>
        <Button variant="secondary" size="sm" onClick={() => query.refetch()}>Retry investigation</Button>
        <Link className="text-accent ml-3" to="?view=activity">Choose a session</Link>
      </Card> : !query.data ? <p role="status" className="text-sm text-ink-muted">Reconstructing evidence…</p>
        : <Results key={query.data.subject.steps[query.data.subject.focusIndex].evidence} report={query.data} peer={peer} />}
    </section>
  );
}
