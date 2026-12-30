import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useSearchParams } from "react-router-dom";
import { api } from "@/lib/api";
import { kindName, runtimeName, timeText, type Activity } from "@/lib/activity";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { CollectionControls } from "@/components/activity/CollectionControls";
import { SessionRow } from "@/components/activity/SessionRow";
import { Timeline } from "@/components/activity/Timeline";
import { InvestigationPanel } from "@/components/activity/InvestigationPanel";

const selectClass = "bg-surface border border-line rounded-lg px-2 py-2 text-sm w-full min-w-0";

function Explorer({ id, data }: { id: string; data: Activity }) {
  const [params, setParams] = useSearchParams();
  const target = params.get("session");
  const [runtime, setRuntime] = useState("");
  const [outcome, setOutcome] = useState("");
  const [tool, setTool] = useState("");
  const [period, setPeriod] = useState("");
  const [filter, setFilter] = useState("");
  const [limit, setLimit] = useState(25);
  const origins = useMemo(() => new Map(data.sessions.map(s => [s.session.id,
    [s.origin?.process?.id, s.origin?.process?.environment, s.origin?.branch, s.origin?.worktreeId, s.session.workspace.worktreeId, s.session.parentId].join(" ")])), [data]);
  const entries = useMemo(() => data.entries.filter(({ event: e }) =>
    (!runtime || e.session.runtime === runtime)
    && (!outcome || e.outcome === outcome)
    && (!tool || e.tool === tool)
    && (!period || e.receivedAt >= data.observedAt - Number(period))
    && [kindName[e.kind], runtimeName[e.session.runtime], e.evidence, e.session.id, origins.get(e.session.id), e.invocationId, e.tool, e.context?.command, e.outcome]
      .join(" ").toLowerCase().includes(filter.toLowerCase().trim().replace(/^#/, ""))),
  [data, origins, runtime, outcome, tool, period, filter]);
  const sessions = useMemo(() => {
    const matching = new Set(entries.map(e => e.event.session.id));
    return data.sessions.filter(s => matching.has(s.session.id));
  }, [entries, data.sessions]);
  const current = target ? sessions.find(s => s.session.id === target) : sessions[0];
  const visible = sessions.slice(0, limit);
  if (current && !visible.includes(current)) visible.unshift(current);
  const selected = entries.filter(({ event }) => event.session.id === current?.session.id).sort((a, b) => a.event.sequence - b.event.sequence);
  const filtering = !!(filter || tool || runtime || period || outcome);
  const resetFilters = () => { setRuntime(""); setTool(""); setOutcome(""); setFilter(""); setPeriod(""); };
  const clear = () => { resetFilters(); setParams({ view: "activity" }); };
  return (
    <section className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">Sessions and events</h2>
        <span className="text-xs text-ink-muted">Checked {timeText(data.observedAt)}</span>
      </div>
      <div className="grid grid-cols-2 lg:grid-cols-[2fr_repeat(4,1fr)] gap-2">
        <Input className="col-span-2 lg:col-span-1" aria-label="Search events" placeholder="Event, session or context ID" type="search"
          value={filter} onChange={e => setFilter(e.target.value)} />
        <select value={runtime} onChange={e => setRuntime(e.target.value)} className={selectClass} aria-label="Runtime">
          <option value="">All runtimes</option>
          {Object.entries(runtimeName).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
        </select>
        <select value={tool} onChange={e => setTool(e.target.value)} className={selectClass} aria-label="Tool">
          <option value="">All tools</option>
          {[...new Set(data.entries.flatMap(({ event }) => event.tool ? [event.tool] : []))].sort().map(t =>
            <option key={t} value={t}>{t}</option>)}
        </select>
        <select value={outcome} onChange={e => setOutcome(e.target.value)} className={selectClass} aria-label="Outcome">
          <option value="">All outcomes</option>
          <option value="failed">Failed</option><option value="succeeded">Succeeded</option>
          <option value="denied">Denied</option><option value="unknown">Unknown</option>
        </select>
        <select value={period} onChange={e => setPeriod(e.target.value)} className={selectClass} aria-label="Receipt time">
          <option value="">All times</option>
          <option value="900000">Last 15 minutes</option><option value="3600000">Last hour</option>
          <option value="86400000">Last 24 hours</option>
        </select>
      </div>
      <div className="flex items-center justify-between gap-2 text-xs text-ink-muted">
        <p>{sessions.length} sessions · {entries.length} events {filtering && "matching filters"}</p>
        {(target || filtering) && <Button size="sm" variant="ghost" onClick={clear}>Clear selection</Button>}
      </div>
      {!sessions.length ? <Card className="text-sm text-ink-muted">No events match these filters.</Card> : (
        <div className="grid lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)] items-start gap-4">
          <Card className="p-0 divide-y divide-line overflow-y-auto max-h-72 lg:max-h-[42rem]">
            {visible.map(s => <SessionRow id={id} key={s.session.id} state={s} selected={current === s} />)}
            {sessions.length > visible.length && <Button className="m-3" variant="secondary" size="sm" onClick={() => setLimit(n => n + 25)}>More sessions</Button>}
          </Card>
          <Card>{current
            ? <Timeline key={current.session.id} id={id} session={current} entries={selected} sessions={data.sessions} resetFilters={resetFilters} />
            : <p className="text-sm text-ink-muted">This session is unavailable or filtered out. Choose another session.</p>}</Card>
        </div>
      )}
    </section>
  );
}

export function ProjectActivity({ id }: { id: string }) {
  const [params] = useSearchParams();
  const query = useQuery({
    queryKey: ["agentbase", id, "activity"], queryFn: () => api.activity(id), retry: false, staleTime: 0,
    refetchInterval: q => q.state.data?.consent.enabled ? 2500 : 15000,
  });
  if (query.isError) return <Card className="space-y-3">
    <p role="alert" className="text-sm">Activity unavailable. Current session states are unknown.</p>
    <Button variant="secondary" size="sm" onClick={() => query.refetch()}>Retry activity</Button>
  </Card>;
  if (!query.data) return <p role="status">Checking activity…</p>;
  if (params.get("investigate") === "1" && params.has("session")) {
    return <InvestigationPanel key={id + params.get("session")} id={id} activity={query.data} subject={params.get("session")!} />;
  }
  return (
    <div className="space-y-5">
      <CollectionControls id={id} data={query.data} />
      {!query.data.entries.length
        ? <p className="text-sm text-ink-muted">No saved events. Activity in other terminals is unknown.</p>
        : <Explorer id={id} data={query.data} />}
    </div>
  );
}
