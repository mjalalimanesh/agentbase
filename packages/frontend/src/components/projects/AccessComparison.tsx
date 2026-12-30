import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { ArrowRightLeft } from "lucide-react";
import { api } from "@/lib/api";
import { layerName } from "@/lib/agentbase";
import { accessCells, capabilities, type AccessCell } from "@/lib/access";
import { runtimeName, type Health, type Runtime } from "@/lib/health";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

const selectClass = "bg-base border border-line rounded-lg text-sm text-ink px-2 py-2 w-full min-w-0 mt-1";
type Column = { id: string; name: string; runtime: Runtime; report: Health };

function Source({ cell, label }: { cell: AccessCell; label: string }) {
  const { partial, layers } = cell.coverage;
  return (
    <div className="min-w-0 space-y-1 text-xs text-ink-muted">
      <strong className="block sm:hidden mb-1">{label}</strong>
      {cell.lines.map((line, i) => <p key={line} className={i === 0 ? "text-sm text-ink" : undefined}>{line}</p>)}
      {partial && <p className="text-warning">Partial evidence</p>}
      {!!layers.length && <p>Parsed · {layers.map(l => layerName[l]).join(", ")}</p>}
      <Link className="inline-block text-accent hover:underline" to={cell.link}>{cell.action}</Link>
    </div>
  );
}

function Matrix({ first, second }: { first: Column; second: Column }) {
  const a = accessCells(first.id, first.report, first.runtime);
  const b = accessCells(second.id, second.report, second.runtime);
  const sameRuntime = first.runtime === second.runtime;
  function label(c: Column) {
    return (first.id === second.id ? "" : c.name + " · ") + runtimeName[c.runtime];
  }
  return (
    <Card className="divide-y divide-line p-0 text-sm">
      <div className="hidden sm:grid grid-cols-[0.72fr_1fr_1fr] p-4 font-medium gap-3 bg-raised/40 [overflow-wrap:anywhere]">
        <span>Capability</span>
        {[first, second].map(c => <div key={c.id + c.runtime}>
          <p>{label(c)}</p>
          <p className="text-xs mt-1 text-ink-muted font-normal">Read {new Date(c.report.observedAt).toLocaleTimeString()}</p>
        </div>)}
      </div>
      {capabilities.map(name => {
        const left = a[name], right = b[name];
        const comparable = sameRuntime && !left.unknown && !right.unknown &&
          !left.coverage.partial && !right.coverage.partial;
        const different = comparable && left.lines.join("\n") !== right.lines.join("\n");
        return (
          <div key={name} role="group" aria-label={name}
            className="grid grid-cols-2 sm:grid-cols-[0.72fr_1fr_1fr] p-4 gap-3 [overflow-wrap:anywhere]">
            <div className="col-span-2 sm:col-span-1">
              <h4 className="font-medium">{name}</h4>
              {different && <Badge variant="accent" className="mt-1.5">Different</Badge>}
            </div>
            <Source cell={left} label={label(first)} />
            <Source cell={right} label={label(second)} />
          </div>
        );
      })}
    </Card>
  );
}

function RuntimeChoice({ label, value, onChange }: {
  label: string; value: Runtime; onChange: (value: Runtime) => void;
}) {
  return <label className="text-xs text-ink-muted min-w-0">{label}
    <select className={selectClass} value={value} onChange={e => onChange(e.target.value as Runtime)}>
      {Object.entries(runtimeName).map(([key, name]) => <option key={key} value={key}>{name}</option>)}
    </select>
  </label>;
}

export function AccessComparison({ id, report }: { id: string; report: Health }) {
  const [open, setOpen] = useState(false);
  const [target, setTarget] = useState("");
  const [checked, setChecked] = useState("");
  const [left, setLeft] = useState<Runtime>("codex");
  const [right, setRight] = useState<Runtime>("codex");
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.getProjects });
  const list = projects.data?.projects ?? [];
  const current = list.find(p => p.id === id);
  const others = list.filter(p => p.id !== id && list.filter(q => q.id === p.id).length === 1);
  const peer = !projects.isError && others.find(p => p.id === checked);
  const selected = open && peer && checked === target ? checked : undefined;
  const pair = useQuery({
    queryKey: ["agentbase", id, "compare-access", selected],
    queryFn: () => Promise.all([api.projectHealth(id), api.projectHealth(selected!)]),
    enabled: !!selected, gcTime: 0, retry: false, staleTime: 0,
  });
  const reset = (next: boolean) => {
    setOpen(next);
    setTarget("");
    setChecked("");
  };
  return (
    <section className="space-y-3 scroll-mt-4" id="configured-access" aria-label="Configured access">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-semibold">Configured access</h3>
        {(open || others.length > 0) && <Button variant="secondary" size="sm" aria-expanded={open}
          onClick={() => reset(!open)}><ArrowRightLeft size={14} />{open ? "This project only" : "Compare projects"}</Button>}
      </div>
      <p className="text-xs leading-relaxed text-ink-muted">Claude Code counts rule declarations across layers. Codex shows selected file values. Runtime flags, trust and managed policies can change the result.</p>
      {!open ? <Matrix first={{ id, report, name: "", runtime: "claude-code" }} second={{ id, report, name: "", runtime: "codex" }} /> :
        <>
          <div className="grid gap-3 sm:grid-cols-[1fr_1.5fr_1fr_auto] items-end">
            <RuntimeChoice label="Current runtime" value={left} onChange={setLeft} />
            <label className="text-xs text-ink-muted min-w-0">Compare with project
              <select className={selectClass} value={target} onChange={e => { setTarget(e.target.value); setChecked(""); }}>
                <option value="">Choose a project</option>
                {others.map(p => <option key={p.id} value={p.id}>{p.name} · #{p.id}</option>)}
              </select>
            </label>
            <RuntimeChoice label="Comparison runtime" value={right} onChange={setRight} />
            <Button disabled={!target || projects.isError || !others.some(p => p.id === target) || pair.isFetching}
              onClick={() => { if (selected) void pair.refetch(); else setChecked(target); }}>
              {selected ? "Read again" : "Compare"}
            </Button>
          </div>
          <p className="text-xs text-ink-muted">Reads both projects independently. A difference compares displayed summaries for the same runtime. Equal counts can hide different rules, server identities and tools.</p>
          {projects.isError || (checked && !peer) ? <p role="alert" className="text-sm text-danger">Project unavailable. Re-scan and choose a trusted project.</p>
            : selected && current && peer && (
              pair.isFetching ? <p role="status" className="text-sm text-ink-muted">Reading both projects…</p>
                : pair.isError || !pair.data ? <p role="alert" className="text-sm text-danger">Could not compare access. Check both projects and read again.</p>
                  : <>
                    <p className="text-xs text-ink-muted sm:hidden">First read {new Date(pair.data[0].observedAt).toLocaleTimeString()} · Second read {new Date(pair.data[1].observedAt).toLocaleTimeString()}</p>
                    <Matrix first={{ id, name: current.name, report: pair.data[0], runtime: left }}
                      second={{ id: peer.id, name: peer.name, report: pair.data[1], runtime: right }} />
                  </>
            )}
        </>}
      <details className="text-xs leading-relaxed text-ink-muted">
        <summary className="cursor-pointer font-medium text-ink">What can this comparison establish?</summary>
        <p className="mt-2">Configured means declared in a file. Availability needs a separate check. A loaded resource needs runtime confirmation. Invocation and completion require separate events. Hypotheses are inferred. Gaps and unsupported values remain unknown. <Link to="?view=activity" className="text-accent hover:underline">Check observed activity</Link></p>
        <p className="mt-2">MCP counts and authentication hints include disabled entries. Filter totals count list entries, including repetitions. Hook counts do not establish activation or execution.</p>
      </details>
    </section>
  );
}
