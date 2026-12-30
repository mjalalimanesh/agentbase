import { useState } from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Activity as Pulse, ArrowRight, FolderOpen, RefreshCw } from "lucide-react";
import { api } from "@/lib/api";
import { timeText, type ActivityGroup, type ActivityOverview } from "@/lib/activity";
import { PageHeader } from "@/components/layout/PageHeader";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { HomeRow } from "@/components/activity/SessionRow";
import { cn } from "@/lib/utils";

function OverviewBody({ data }: { data: ActivityOverview | null | undefined }) {
  const [filter, setFilter] = useState<ActivityGroup>("recent");
  const [project, setProject] = useState("");
  const [limit, setLimit] = useState(20);
  if (data === null) return <Card role="alert">Activity unavailable. Check the local service and refresh.</Card>;
  if (!data) return <p role="status">Checking project streams…</p>;
  if (!data.enabled) return <Card className="space-y-3 text-sm">
    <h2 className="font-semibold">AgentBase backend is off</h2>
    <p>Start the development server with the Rust backend to review sessions and configuration.</p>
    <Link className="text-accent" to="/library">Open configuration library</Link>
  </Card>;
  const selected = data.projects.filter(p => !project || p.id === project);
  const projects = selected.filter(p => p.activity);
  const unobserved = (project ? 0 : data.excluded) + selected.length - projects.length;
  const count = (key: "running" | "attention" | "total") => projects.reduce((n, p) => n + (p.activity?.[key] ?? 0), 0);
  const total = count("total");
  const enabled = projects.filter(p => p.activity?.enabled);
  const results = projects.flatMap(p => p.activity!.sessions
    .filter(state => state.groups.includes(filter))
    .map(state => ({ id: p.id, name: p.name, state })))
    .sort((a, b) => b.state.lastAt - a.state.lastAt);
  const matched = count(filter === "recent" ? "total" : filter);
  const summary = [
    ["recent", "Sessions", total], ["running", "Running", count("running")], ["attention", "Needs review", count("attention")],
  ] as const;
  if (project && !selected.length) return (
    <Card role="alert" className="space-y-3 text-sm">
      <p>This project is no longer available. Check its directory and trust settings.</p>
      <Button variant="secondary" onClick={() => { setProject(""); setLimit(20); }}>Show all projects</Button>
    </Card>
  );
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
          {enabled.length} of {selected.length} {selected.length === 1 ? "project" : "projects"} enabled · Checked {timeText(data.observedAt)}
        </div>
      </div>
      {unobserved > 0 && <p role="alert" className="border-l-2 border-warning pl-3 text-sm">
        {unobserved} {unobserved === 1 ? "project" : "projects"} unavailable. Check project trust and storage permissions. Counts are incomplete.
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
              <h2 className="font-semibold">{filter === "recent" ? "Recent sessions" : filter === "running" ? "Running sessions" : "Needs review"}</h2>
              <Card className="divide-y divide-line p-0 overflow-hidden">
                {results.slice(0, limit).map(row => <HomeRow key={row.state.session.id} {...row} />)}
                {!results.length && <p className="p-5 text-sm text-ink-muted">No matching sessions in the available projects.</p>}
              </Card>
              {results.length > limit && <Button variant="secondary" onClick={() => setLimit(n => n + 20)}>Show more</Button>}
              {results.length < matched && <p className="text-xs text-ink-muted">Showing up to 20 matches per project. Open a project to see earlier events.</p>}
            </>
          ) : unobserved > 0 && projects.length === 0 ? (
            <Card className="space-y-3 text-sm">
              <h2 className="font-semibold">No project streams could be checked</h2>
              <p className="text-ink-muted">Current activity is unknown.</p>
              <Link className="text-accent hover:underline" to="/settings">Review project directories</Link>
            </Card>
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
              <div key={p.id} className="p-4 space-y-2">
                <Link to={`/projects/${p.id}?view=activity`} className="flex gap-3 items-center hover:text-accent">
                  <FolderOpen size={16} className="text-ink-muted shrink-0" />
                  <span className="min-w-0 flex-1">
                    <span className="block text-sm font-medium [overflow-wrap:anywhere]">{p.name}</span>
                    <span className="block text-xs text-ink-muted mt-1">
                      {p.activity ? (p.activity.enabled ? "Enabled" : "Off") + " · " + p.activity.total + " sessions" : "Unavailable"}
                    </span>
                  </span>
                  <ArrowRight size={14} className="text-ink-dim" />
                </Link>
                <Link aria-label={"Review configuration for " + p.name} className="inline-block ml-7 text-xs text-accent hover:underline" to={`/projects/${p.id}?view=health`}>
                  Review configuration
                </Link>
              </div>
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
      <OverviewBody data={query.isError ? null : query.data} />
    </>
  );
}
