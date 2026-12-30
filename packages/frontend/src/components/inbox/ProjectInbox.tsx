import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { api } from "@/lib/api";
import { timeText } from "@/lib/activity";
import { categories, states, type Change, type Report, type State } from "@/lib/inbox";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Finding } from "@/components/inbox/Finding";
import { NoticeSettings, selectStyle } from "@/components/inbox/NoticeSettings";

const messages = {
  acknowledge: "Finding acknowledged.", open: "Reopened for review.", investigate: "Investigation marked in progress.",
  except: "Exception saved for this group.",
};

function Coverage({ report }: { report: Report }) {
  return <div className="text-xs text-ink-muted space-y-1">
    <p>Current files, saved changes and retained events · {timeText(report.observedAt)} · {report.enabled ? "Collection enabled" : "Collection off"}</p>
    {!report.enabled && <p>Only previously recorded activity is available. <Link className="text-accent hover:underline" to="?view=activity">Review collection</Link></p>}
    <p>Snapshot pairs checked · {report.historyCoverage.compared}
      {" · "}<Link className="text-accent hover:underline" to="?view=history">Review history</Link></p>
    {report.incomplete && <div className="border-l-2 border-warning pl-3 space-y-1 py-1">
      <p>Coverage is incomplete. Unobserved activity and effective permissions are unknown.</p>
      {report.missingSnapshots > 0 && <p>Events without a linked snapshot · {report.missingSnapshots}</p>}
      {report.incompleteSnapshots > 0 && <p>Incomplete or older snapshots · {report.incompleteSnapshots}</p>}
      {report.historyCoverage.partial > 0 && <p>Partial snapshot comparisons · {report.historyCoverage.partial}</p>}
      {report.historyCoverage.unavailable > 0 && <p>Snapshot pairs unavailable · {report.historyCoverage.unavailable}</p>}
      {report.gaps > 0 && <p>Sessions with missing or uncertain evidence · {report.gaps}</p>}
      {report.summary.omitted > 0 && <p>{report.summary.omitted} groups beyond the display limit. The list prioritizes active high-severity groups and keeps previews from each category.</p>}
    </div>}
  </div>;
}

function Review({ report, busy, submit }: { report: Report; busy: boolean; submit: (change: Change) => void }) {
  const [params, setParams] = useSearchParams();
  const focus = params.get("alert");
  const [tab, filter] = useState("all");
  const [state, show] = useState<State | "active" | "all">("active");
  const [source, from] = useState("all");
  const [priority, choose] = useState("all");
  const [limit, more] = useState(25);
  const { summary } = report;
  const rows = report.groups.filter(g => {
    if (focus) return g.id === focus;
    const matchesState = state === "active" ? ["open", "investigating"].includes(g.review.state)
      : state === "all" || state === g.review.state;
    const evidence = g.session ? "runtime" : g.history ? "history" : "files";
    return matchesState && (tab === "all" || g.category === tab)
      && (priority === "all" || g.severity === priority)
      && (source === "all" || source === evidence || (source === "experimental" && g.experimental));
  });
  const counts = { security: summary.security, failure: summary.failed, blocked: summary.blocked, milestone: summary.milestones };
  function clear() {
    setParams({ view: "inbox" }); filter("all"); show("active"); from("all"); choose("all"); more(25);
  }
  return <div className="space-y-4">
    <Coverage report={report} />
    <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
      {Object.entries(counts).map(([key, count]) =>
        <button type="button" key={key} aria-pressed={tab === key && !focus}
          onClick={() => { clear(); filter(tab === key ? "all" : key); }}
          className={cn("text-left p-4 rounded-lg bg-surface border", tab === key && !focus ? "border-accent" : "border-line hover:border-line-strong")}>
          <span className="text-xs text-ink-muted block">{categories[key as keyof typeof counts]} · active</span>
          <span className="block mt-1 font-semibold text-2xl tabular-nums">{count}</span>
        </button>)}
    </div>
    <NoticeSettings key={report.preferenceStamp} report={report} busy={busy} submit={submit} />
    {focus ? <Button size="sm" variant="secondary" onClick={clear}>All project findings</Button> :
      <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
        <select className={selectStyle} aria-label="Review status" value={state} onChange={e => show(e.target.value as typeof state)}>
          <option value="active">Active reviews</option><option value="all">All statuses</option>
          {Object.entries(states).map(([key, text]) => <option value={key} key={key}>{text}</option>)}
        </select>
        <select className={selectStyle} aria-label="Category" value={tab} onChange={e => filter(e.target.value)}>
          <option value="all">All categories</option>
          {Object.entries(categories).map(([key, text]) => <option value={key} key={key}>{text}</option>)}
        </select>
        <select className={selectStyle} aria-label="Evidence" value={source} onChange={e => from(e.target.value)}>
          <option value="all">All evidence</option><option value="runtime">Runtime events</option>
          <option value="files">Current files</option><option value="history">Saved changes</option>
          <option value="experimental">Experimental</option>
        </select>
        <select className={selectStyle} aria-label="Severity" value={priority} onChange={e => choose(e.target.value)}>
          <option value="all">All severities</option>
          <option value="high">High</option><option value="medium">Medium</option><option value="low">Low</option>
        </select>
      </div>}
    <div className="flex items-center flex-wrap justify-between gap-2">
      <h3 className="text-sm font-medium">{rows.length} matching {rows.length === 1 ? "group" : "groups"} · {summary.high} active high severity</h3>
      <span className="text-xs text-ink-muted">Severity measures impact. Confidence measures evidence.</span>
    </div>
    <Card className="divide-y divide-line p-0">
      {rows.slice(0, limit).map(group => <Finding key={group.id} group={group} focused={focus === group.id} busy={busy}
        act={decision => submit({ action: "review", id: group.id, stamp: group.stamp, decision })} />)}
      {!rows.length && <div className="p-5 text-sm text-ink-muted">
        {focus ? "This finding is no longer available. Check the project inbox for current evidence." :
          summary.omitted ? "No displayed groups match these filters. Other evidence may be outside the display limit." :
          summary.total > 0 ? "No groups match these filters." : "No findings in the available evidence. Activity outside connected streams is unknown."}
      </div>}
    </Card>
    {rows.length > limit && <Button variant="secondary" size="sm" onClick={() => more(limit + 25)}>More findings</Button>}
  </div>;
}

export default function ProjectInbox({ id }: { id: string }) {
  const cache = useQueryClient();
  const key = ["agentbase", id, "inbox"];
  const query = useQuery({ queryKey: key, queryFn: () => api.inbox(id), retry: false, staleTime: 0, refetchInterval: 30000 });
  const change = useMutation({
    mutationFn: (request: Change) => api.updateInbox(id, request),
    onMutate: () => cache.cancelQueries({ queryKey: key }),
    onSuccess: data => {
      cache.setQueryData(key, data);
      void cache.invalidateQueries({ queryKey: ["agentbase", "inboxes"] });
      void cache.invalidateQueries({ queryKey: ["agentbase", "notices"] });
    },
    onError: () => { void query.refetch(); },
  });
  const last = change.variables;
  return <section className="space-y-4">
    <div className="flex items-center justify-between gap-2 flex-wrap">
      <div className="space-y-1">
        <h2 className="font-semibold">Project inbox</h2>
        <Link to="/inbox" className="text-xs text-accent hover:underline">All project streams</Link>
      </div>
      <Button size="sm" variant="secondary" disabled={query.isFetching || change.isPending} onClick={() => {
        change.reset(); void query.refetch();
      }}><RefreshCw size={14} />Refresh inbox</Button>
    </div>
    {change.error && <p role="alert" className="text-sm text-warning">{change.error.message}</p>}
    {change.isSuccess && last && <p role="status" className="text-sm text-success">
      {last.action === "review" ? messages[last.decision.mode] : last.action === "reset" ? "Notifications reset." : "Preferences saved."}
    </p>}
    {query.error ? <Card role="alert" className="text-sm">Project inbox unavailable. Coverage is unknown. Refresh to retry.</Card> :
      query.data ? <Review report={query.data} busy={change.isPending} submit={change.mutate} /> :
        <p role="status" className="text-sm text-ink-muted">Checking evidence…</p>}
  </section>;
}
