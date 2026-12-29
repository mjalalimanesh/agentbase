import { useState } from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Activity as Pulse, ArrowRight, FolderOpen, RefreshCw } from "lucide-react";
import { api } from "@/lib/api";
import { needsAttention, timeText, type ActivityOverview } from "@/lib/activity";
import { PageHeader } from "@/components/layout/PageHeader";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { SessionRow } from "@/components/activity/SessionRow";
import { cn } from "@/lib/utils";

type Overview = Extract<ActivityOverview, { enabled: true }>;

function OverviewBody({ data }: { data: Overview }) {
  const [filter, setFilter] = useState<"recent" | "active" | "attention">("recent");
  const [project, setProject] = useState("");
  const [limit, setLimit] = useState(20);
  const selected = data.projects.filter(p => !project || p.id === project);
  const projects = selected.filter(p => p.activity);
  const unobserved = data.excluded + selected.length - projects.length;
  const count = (key: "running" | "attention" | "total") => projects.reduce((n, p) => n + (p.activity?.[key] ?? 0), 0);
  const total = count("total");
  const enabled = projects.filter(p => p.activity?.enabled);
  const sessions = projects.flatMap(p => p.activity!.sessions.map(state => ({ id: p.id, name: p.name, state })))
    .sort((a, b) => b.state.lastAt - a.state.lastAt);
  const results = sessions.filter(({ state }) =>
    filter === "recent" || (filter === "active" ? state.status === "running" : needsAttention(state)));
  const summary = [
    ["recent", "Sessions", total], ["active", "Running", count("running")], ["attention", "Needs review", count("attention")],
  ] as const;
  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center gap-3 justify-between">
        <select className="rounded-lg bg-surface border border-line px-3 py-2 text-sm text-ink max-w-full"
          aria-label="Project" value={project} onChange={e => { setProject(e.target.value); setLimit(20); }}>
          <option value="">All projects</option>
          {data.projects.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select>
        <div className="flex flex-wrap items-center gap-2 text-xs text-ink-muted">
          <span className={cn("w-2 h-2 rounded-full", enabled.length ? "bg-success" : "bg-ink-dim")} />
          {enabled.length} of {projects.length} projects enabled · Checked {timeText(data.observedAt)}
        </div>
      </div>
      {unobserved > 0 && <p role="alert" className="border-l-2 border-warning pl-3 text-sm">
        {unobserved} projects unavailable. Check project trust and storage permissions. Counts are incomplete.
      </p>}
      {total > 0 && (
        <div className="grid grid-cols-3 gap-2 sm:gap-4">
          {summary.map(([mode, label, n]) => (
            <button key={mode} type="button" aria-pressed={filter === mode}
              onClick={() => { setFilter(mode); setLimit(20); }}
              className={cn("rounded-xl border text-left px-3 py-3 sm:p-5 bg-surface transition-colors",
                filter === mode ? "border-accent" : "border-line hover:border-line-strong")}>
              <span className="block text-xs sm:text-sm text-ink-muted">{label}</span>
              <span className={cn("block text-2xl sm:text-3xl mt-2 font-semibold tabular-nums",
                n && mode === "attention" ? "text-danger" : "text-ink")}>{n}</span>
            </button>
          ))}
        </div>
      )}
      <div className="grid items-start gap-6 xl:grid-cols-[minmax(0,1fr)_17rem]">
        <section className="min-w-0 space-y-3">
          {total > 0 ? (
            <>
              <h2 className="font-semibold">{filter === "recent" ? "Recent sessions" : filter === "active" ? "Running sessions" : "Needs review"}</h2>
              <Card className="divide-y divide-line p-0 overflow-hidden">
                {results.slice(0, limit).map(row => <SessionRow key={row.state.session.id} {...row} />)}
                {!results.length && <p className="p-5 text-sm text-ink-muted">No matching sessions in the recent list.</p>}
              </Card>
              {results.length > limit && <Button variant="secondary" onClick={() => setLimit(n => n + 20)}>Show more</Button>}
              {sessions.length < total && <p className="text-xs text-ink-muted">Showing the 20 most recent sessions per project. Open a project to see earlier events.</p>}
            </>
          ) : (
            <Card className="p-6 sm:p-8 space-y-4">
              <Pulse size={28} className="text-accent" />
              <h2 className="text-lg font-semibold">{enabled.length ? "Waiting for a stream" : "See a run as it happens"}</h2>
              <p className="text-sm text-ink-muted max-w-lg leading-relaxed">
                Choose a project, enable local collection and connect a Codex or Claude Code stream from your terminal.
                AgentBase keeps selected event metadata for up to seven days. Other sessions stay private.
              </p>
              <Link className="inline-flex gap-2 items-center text-sm font-medium text-accent hover:underline"
                to={projects.length === 1 ? `/projects/${projects[0].id}?view=activity` : projects.length ? "/projects" : "/settings"}>
                {projects.length === 1 ? "Open project activity" : projects.length ? "Choose a project" : "Add a project directory"} <ArrowRight size={15} />
              </Link>
            </Card>
          )}
        </section>
        <section className="space-y-3">
          <h2 className="font-semibold">Project streams</h2>
          <Card className="divide-y divide-line p-0 overflow-hidden">
            {selected.map(p => (
              <Link key={p.id} to={`/projects/${p.id}?view=activity`} className="flex gap-3 items-center p-4 hover:bg-raised/60">
                <FolderOpen size={16} className="text-ink-muted shrink-0" />
                <span className="min-w-0 flex-1">
                  <span className="block text-sm font-medium [overflow-wrap:anywhere]">{p.name}</span>
                  <span className="block text-xs text-ink-muted mt-1">
                    {p.activity ? (p.activity.enabled ? "Enabled" : "Off") + " · " + p.activity.total + " sessions" : "Unavailable"}
                  </span>
                </span>
                <ArrowRight size={14} className="text-ink-dim" />
              </Link>
            ))}
            {!selected.length && <p className="p-4 text-sm text-ink-muted">No trusted projects found.</p>}
          </Card>
          <p className="text-xs leading-relaxed text-ink-muted">Only connected streams are visible. After a minute without evidence, an unfinished run becomes unknown.</p>
        </section>
      </div>
    </div>
  );
}

export default function ActivityHome() {
  const query = useQuery({
    queryKey: ["agentbase", "overview"], queryFn: api.activityHome,
    retry: false, staleTime: 0, refetchInterval: 5000,
  });
  return (
    <>
      <PageHeader title="Activity" description="Runtime sessions and tool outcomes across your projects."
        actions={<Button variant="secondary" size="sm" disabled={query.isFetching} onClick={() => query.refetch()}>
          <RefreshCw size={14} />Refresh
        </Button>} />
      {query.isError ? <Card role="alert">Activity unavailable. Check the local service and refresh.</Card>
        : !query.data ? <p role="status">Checking project streams…</p>
        : !query.data.enabled ? <Card className="space-y-3 text-sm">
          <h2 className="font-semibold">AgentBase backend is off</h2>
          <p>Start the development server with the Rust backend to review sessions and configuration.</p>
          <Link className="text-accent" to="/library">Open configuration library</Link>
        </Card> : <OverviewBody data={query.data} />}
    </>
  );
}
