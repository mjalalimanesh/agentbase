import { useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { api } from "@/lib/api";
import type { Catalog, Decision, Detail, Plan, Row, Selection } from "@/lib/profiles";
import { ProfileAction, type ActionProps } from "@/components/profiles/ProfileAction";
import { ResolveRow } from "@/components/profiles/ResolveRow";
import { TargetChoice, short } from "@/components/profiles/ProfileParts";
import { BatchDiff } from "@/components/projects/ChangeReview";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";

interface Props extends ActionProps { detail: Detail; catalog: Catalog; runtimes: string[]; refresh: () => void }

function initial({ manifest, assignment, version }: Detail): Selection {
  if (assignment?.selection.version.revision === version.revision) return assignment.selection;
  const targets = new Set<string>();
  for (const { spec } of manifest.items) {
    if (spec.kind === "claude" || spec.kind === "hooks") targets.add("claude-code");
    if (spec.kind === "codex" || spec.kind === "hooks") targets.add("codex");
    if (spec.kind === "resource") spec.agents.forEach(t => targets.add(t));
  }
  return { version, targets: assignment?.selection.targets ?? Array.from(targets), choices: [] };
}

function Decisions({ plan }: { plan: Plan }) {
  const { selection } = plan;
  return <div className="text-sm space-y-2">
    <p>Revision <code>{short(selection.version.revision)}</code> · {selection.targets.join(", ")}</p>
    {selection.choices.length > 0 && <ul className="space-y-1 text-xs">
      {selection.choices.map(({ slot, target, decision }) => {
        const row = plan.rows.find(r => r.slot === slot && r.target === target);
        return <li key={slot + "/" + target}>{slot} · {target} · {decision.mode}
          {decision.mode === "map" && <> · {row?.path ?? "Missing"} · {short(decision.revision)}</>}
          {decision.mode === "override" && <> · {row?.desired}</>}
        </li>;
      })}
    </ul>}
    {!!plan.blocked && <p>Unresolved rows · {plan.blocked}. Applying files is blocked until these are resolved.</p>}
  </div>;
}

function Actions({ id, done, plan }: ActionProps & { plan: Plan }) {
  const { selection, token, assigned, changes } = plan;
  const files = changes?.files.length ?? 0;
  return <Card className="space-y-3 text-sm">
    <h4 className="font-medium">Dry run · {files} {files === 1 ? "file" : "files"} selected</h4>
    {changes ? <BatchDiff plan={changes} /> : <p className="text-ink-muted">No file changes selected.</p>}
    {plan.blocked > 0 && <p className="border-l-2 border-warning pl-3">Resolve {plan.blocked} pending {plan.blocked === 1 ? "row" : "rows"} to apply.</p>}
    <div className="flex gap-2 flex-wrap">
      {assigned ? <ProfileAction id={id} done={done} operation={{ action: "check", selection, token }}
        label="Record check" title="Record this comparison?" confirm="Record check"
        description="Add the counts of differences and pending rows to project history. This keeps your current assignment and rollback intact.">
        <Decisions plan={plan} />
      </ProfileAction> : <ProfileAction id={id} done={done} operation={{ action: "assign", selection, token, apply: false }}
        label="Assign only" title="Save this assignment?" confirm="Save assignment"
        description="Save the version, targets and decisions in this project. No project files will change. This becomes your latest reversible assignment.">
        <Decisions plan={plan} />
      </ProfileAction>}
      {files > 0 && <ProfileAction id={id} done={done} operation={{ action: "assign", selection, token, apply: true }}
        label="Review application" variant="primary" title="Apply settings to this project?" confirm="Apply changes"
        description="Save the assignment and apply the selected settings. Resource mappings stay local. Nothing is downloaded or executed by AgentBase."
        disabled={plan.blocked > 0}>
        <Decisions plan={plan} />
        {changes && <BatchDiff plan={changes} />}
      </ProfileAction>}
    </div>
  </Card>;
}

export function ProfileSync({ id, detail, catalog, runtimes, refresh, done }: Props) {
  const [selection, choose] = useState(() => initial(detail));
  const [started, start] = useState(false);
  const [pending, filter] = useState(false);
  const [limit, show] = useState(30);
  const report = useQuery({
    queryKey: ["agentbase", id, "profiles", "compare", selection], queryFn: () => api.profilePlan(id, selection),
    enabled: started && !!selection.targets.length, retry: false, gcTime: 0, placeholderData: keepPreviousData,
    refetchOnWindowFocus: false,
  });
  const plan = started && selection.targets.length ? report.data : null;
  const specs = new Map(detail.manifest.items.map(item => [item.slot, item.spec]));
  const match = (row: Row) => (c: Selection["choices"][number]) => c.slot === row.slot && c.target === row.target;
  const decide = (row: Row, decision?: Decision) => {
    const choices = selection.choices.filter(c => !match(row)(c));
    if (decision) choices.push({ slot: row.slot, target: row.target, decision });
    choose({ ...selection, choices });
  };
  const shown = plan?.rows.filter(row => !pending || row.blocked) ?? [];
  const common = ["claude-code", "codex"];
  const rest = runtimes.filter(t => !common.includes(t));
  const targetIds = selection.targets;
  function select(targets: string[]) {
    start(false);
    filter(false);
    show(30);
    choose({ version: detail.version, targets: [...targets], choices: [] });
  }
  return <div className="space-y-4">
    <div className="space-y-1.5">
      <h3 className="font-semibold">Compare with this project</h3>
      <p className="text-sm text-ink-muted">Choose agents to see differences. Changing targets resets draft decisions. No project files change during comparison.</p>
    </div>
    <TargetChoice label="Settings and references" options={common} values={targetIds} set={select} />
    {rest.length > 0 && <details className="text-sm" open={targetIds.some(id => rest.includes(id)) || undefined}>
      <summary className="cursor-pointer text-ink-muted">Other agents · {targetIds.filter(id => rest.includes(id)).length} selected</summary>
      <div className="pt-2"><TargetChoice label="References only" values={targetIds} options={rest} set={select} /></div>
    </details>}
    <div className="flex flex-wrap items-center gap-2">
      <Button size="sm" variant={started ? "secondary" : "primary"} disabled={report.isFetching || !targetIds.length} onClick={() => {
        if (started) { refresh(); void report.refetch(); } else start(true);
      }}>
        {started && <RefreshCw size={13} />}{started ? "Refresh comparison" : "Compare project"}
      </Button>
      {detail.assignment && <Button size="sm" variant="ghost" onClick={() => {
        start(false); filter(false); choose(initial(detail));
      }}>Reset decisions</Button>}
      {report.isFetching && <span role="status" className="text-sm text-ink-muted">Comparing local files…</span>}
    </div>
    {started && report.error && <p role="alert" className="text-sm text-warning">{report.error.message}</p>}
    {plan && <fieldset disabled={report.isFetching || report.isError} className="min-w-0 space-y-4">
      <div className="flex flex-wrap items-center gap-3 text-sm">
        <Badge variant={plan.blocked ? "warning" : "success"}>{plan.blocked ? plan.blocked + " pending" : "All decisions resolved"}</Badge>
        <span>{plan.rows.length} rows · {plan.assigned ? "Saved assignment" : "Draft"}</span>
        <label className="inline-flex items-center gap-2"><input type="checkbox" className="accent-accent" checked={pending} onChange={e => filter(e.target.checked)} />Pending only</label>
      </div>
      {plan.gaps > 0 && <p className="text-sm text-ink-muted">Incomplete catalog · {plan.gaps} {plan.gaps === 1 ? "gap" : "gaps"}. Some resources may need manual review.</p>}
      {shown.length > 0 ? <Card className="p-0">
        <ul className="divide-y divide-line">
          {shown.slice(0, limit).map(row => <ResolveRow key={row.target + "/" + row.slot} row={row}
            spec={specs.get(row.slot)!} candidates={catalog.candidates} decision={selection.choices.find(match(row))?.decision}
            set={d => decide(row, d)} />)}
        </ul>
      </Card> : <p className="text-sm text-ink-muted">{pending ? "No pending entries." : "Empty profile. There are no settings or resources to compare."}</p>}
      {limit < shown.length && <Button variant="secondary" size="sm" onClick={() => show(limit + 30)}>Show more</Button>}
      {!report.isFetching && !report.isError && <Actions plan={plan} id={id} done={done} />}
    </fieldset>}
  </div>;
}
