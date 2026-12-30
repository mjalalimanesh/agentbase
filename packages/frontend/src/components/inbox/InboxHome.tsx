import { useState } from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { ArrowRight, BellRing, ChevronRight, RefreshCw } from "lucide-react";
import { api } from "@/lib/api";
import { runtimeName, timeText } from "@/lib/activity";
import { categories, severity, type Category, type Overview } from "@/lib/inbox";
import { DesktopSettings } from "@/components/inbox/DesktopAlerts";
import { briefTitle } from "@/components/inbox/guidance";
import { PageHeader } from "@/components/layout/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

const rank = { high: 0, medium: 1, low: 2 };
const control = "text-sm rounded-lg bg-surface px-3 py-2 max-w-full border border-line";
const projectLink = (id: string) => "/projects/" + encodeURIComponent(id) + "?view=inbox";

function Streams({ data }: { data: Overview | null | undefined }) {
  const [project, select] = useState("");
  const [category, filter] = useState<Category | "">("");
  const [limit, more] = useState(25);
  if (data === null) return <Card role="alert">Inbox unavailable. Check the local service and refresh.</Card>;
  if (!data) return <p role="status">Reading inbox…</p>;
  if (!data.enabled) return <Card>Start the AgentBase backend to review project streams.</Card>;
  const selected = data.projects.filter(p => !project || p.id === project);
  if (project && !selected.length) return <Card role="alert" className="space-y-3 text-sm">
    <p>This project is no longer available. Check its directory and trust settings.</p>
    <Button variant="secondary" onClick={() => { select(""); more(25); }}>Show all projects</Button>
  </Card>;
  const missing = (project ? 0 : data.excluded) + selected.filter(p => !p.inbox).length;
  const unavailable = missing > 0 && !selected.some(p => p.inbox);
  const key = category ? ({ failure: "failed", security: "security", milestone: "milestones", blocked: "blocked" } as const)[category] : "open";
  const matches = selected.reduce((n, p) => n + (p.inbox?.summary[key] ?? 0), 0);
  const rows = selected.flatMap(p => p.inbox?.recent
    .filter(g => !category || g.category === category)
    .slice(0, 20).map(g => ({ group: g, project: p })) ?? [])
    .sort((a, b) => rank[a.group.severity] - rank[b.group.severity] || b.group.latestAt - a.group.latestAt);
  return <div className="space-y-5">
    <div className="flex gap-3 items-center flex-wrap">
      <select aria-label="Inbox project" value={project} className={control} onChange={e => { select(e.target.value); more(25); }}>
        <option value="">All projects</option>
        {data.projects.map(p => <option value={p.id} key={p.id}>{p.name}</option>)}
      </select>
      <select aria-label="Inbox category" value={category} className={control} onChange={e => { filter(e.target.value as Category | ""); more(25); }}>
        <option value="">All categories</option>
        {Object.entries(categories).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
      </select>
      <span className="text-xs text-ink-muted sm:ml-auto">Updated {timeText(data.observedAt)}</span>
    </div>
    {missing > 0 && <p role="alert" className="text-sm border-l-2 border-warning pl-3">
      {missing} unavailable projects. Check trust and storage permissions. Counts are incomplete.
    </p>}
    <div className="grid gap-5 items-start lg:grid-cols-[minmax(0,1fr)_18rem]">
      <section className="space-y-3 min-w-0">
        <h2 className="font-semibold">Active groups · {unavailable ? "Unknown" : matches}</h2>
        {rows.length ? <Card className="p-0 divide-y divide-line">
          {rows.slice(0, limit).map(({ group: g, project: p }) =>
            <Link key={p.id + g.id} to={projectLink(p.id) + "&alert=" + g.id}
              className="flex gap-3 items-start hover:bg-raised/50 px-4 py-4">
              <Badge variant={severity[g.severity]} className="capitalize">{g.severity}</Badge>
              <span className="flex-1 min-w-0 space-y-1">
                <span className="block text-sm font-medium">{briefTitle(g)}{g.count > 1 && " × " + g.count}</span>
                <span className="block text-xs text-ink-muted [overflow-wrap:anywhere]">
                  {p.name} · {g.runtime ? runtimeName[g.runtime] : "Unknown runtime"} · {categories[g.category]}{(g.rule === "accessExpansion" || g.rule === "hookChange") && " · Saved changes"}{g.experimental && " · Experimental"}
                </span>
                <span className="block text-xs text-ink-muted">{timeText(g.latestAt)}</span>
              </span>
              <ChevronRight size={15} className="text-ink-muted shrink-0 mt-1" />
            </Link>)}
        </Card> : <Card className="p-6 space-y-3">
          <BellRing size={22} className="text-accent" />
          <h3 className="font-medium">{unavailable ? "No projects could be checked" : category ? "No matching groups" : "No active findings"}</h3>
          <p className="text-sm text-ink-muted">This view includes connected streams and saved permission and hook changes. Open a project inbox to check current configuration.</p>
          <Link to="/" className="inline-flex items-center gap-1 text-sm text-accent">Open activity <ArrowRight size={14} /></Link>
        </Card>}
        {rows.length > limit && <Button variant="secondary" size="sm" onClick={() => more(limit + 25)}>Show more</Button>}
        {matches > rows.length && <p className="text-xs text-ink-muted">Showing up to 20 matches per project, prioritized by severity. Open a project for remaining findings.</p>}
      </section>
      <section className="space-y-3 min-w-0">
        <h2 className="font-semibold">Project health</h2>
        <Card className="divide-y divide-line p-0">
          {selected.map(({ id, name, inbox }) => <Link key={id} to={projectLink(id)} className="p-4 space-y-1 block hover:bg-raised/50">
            <span className="flex gap-2 items-center justify-between">
              <span className="min-w-0 [overflow-wrap:anywhere] text-sm font-medium">{name}</span>
              <ChevronRight size={14} className="shrink-0" />
            </span>
            {inbox ? <>
              <span className="block text-xs">{inbox.summary.high} high · {inbox.summary.failed} {inbox.summary.failed === 1 ? "failure" : "failures"} · {inbox.summary.blocked} blocked</span>
              <span className="block text-xs text-ink-muted">{inbox.summary.security} security · {inbox.summary.milestones} {inbox.summary.milestones === 1 ? "milestone" : "milestones"}</span>
              {inbox.incomplete && <span className="block text-xs text-warning">Incomplete evidence</span>}
            </> : <span className="text-xs text-warning">Unavailable</span>}
          </Link>)}
          {!selected.length && <p className="p-4 text-sm text-ink-muted">No trusted projects available.</p>}
        </Card>
        <p className="text-xs text-ink-muted leading-relaxed">Counts include open reviews and investigations. Notifications are configured in each project inbox.</p>
      </section>
    </div>
  </div>;
}

export default function InboxHome() {
  const query = useQuery({
    queryKey: ["agentbase", "inboxes"], queryFn: api.inboxOverview,
    refetchInterval: 15000, retry: false,
  });
  return <>
    <PageHeader title="Inbox" description="Runtime outcomes, blocked work, security signals and saved configuration changes."
      actions={<Button size="sm" variant="secondary" disabled={query.isFetching} onClick={() => query.refetch()}>
        <RefreshCw size={14} />Refresh
      </Button>} />
    <DesktopSettings />
    <Streams data={query.isError ? null : query.data} />
  </>;
}
