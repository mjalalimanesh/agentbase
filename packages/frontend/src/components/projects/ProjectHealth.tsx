import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link, useLocation, useSearchParams } from "react-router-dom";
import { ArrowUpRight, ChevronRight, ShieldCheck, TriangleAlert } from "lucide-react";
import { api } from "@/lib/api";
import { layerName } from "@/lib/agentbase";
import { authName, guidance, runtimeName, type Health, type Finding } from "@/lib/health";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { AccessComparison } from "@/components/projects/AccessComparison";
import { Card } from "@/components/ui/card";

const severity = { high: "danger", medium: "warning", low: "default" } as const;
const transport = { tls: "TLS URL", cleartext: "Cleartext URL", stdio: "Local command", loopback: "Loopback URL", unknown: "Unknown transport" };
const serverAnchor = (layer: string, id: string) => "server-" + layer + "-" + id;

function SourceLink({ item }: { item: Finding }) {
  const label = <>{item.source} <ArrowUpRight className="inline" size={13} /></>;
  const style = "text-accent hover:underline";
  if (item.family === "mcp") return <a href={"#" + serverAnchor(item.layer, item.reference)} className={style}>{label}</a>;
  const view = { skills: "sources", hooks: "hooks", settings: "settings", instructions: "context" }[item.family];
  return <Link className={style} to={"?view=" + view + (item.runtime === "codex" ? "&runtime=codex" : "")}>{label}</Link>;
}

function Findings({ report }: { report: Health }) {
  const [filter, setFilter] = useState("all");
  const [expanded, setExpanded] = useState(false);
  const [params] = useSearchParams();
  const reference = params.get("finding");
  const match = (item: Finding) => reference === item.reference && (!params.get("check") || params.get("check") === item.check);
  const items = report.findings.filter(f => filter === "all" || f.severity === filter)
    .sort((a, b) => Number(match(b)) - Number(match(a)));
  return (
    <section className="space-y-3">
      <div className="flex flex-wrap gap-3 items-center justify-between">
        <h3 className="font-semibold text-sm">Review findings · {items.length}{report.truncated && "+"}</h3>
        <select aria-label="Filter by severity" className="rounded-md border border-line bg-base px-2 py-1.5 text-sm"
          value={filter} onChange={e => { setExpanded(false); setFilter(e.target.value); }}>
          <option value="all">All severities</option>
          {Object.keys(severity).map(s => <option key={s} value={s}>{s[0].toUpperCase() + s.slice(1)} · {report.findings.filter(f => f.severity === s).length}</option>)}
        </select>
      </div>
      {reference && !items.some(match) && <p className="text-xs text-warning">This finding has changed or is unavailable in the current scan.</p>}
      {report.truncated && <p className="text-xs text-ink-muted">Showing the first 300 findings by severity.</p>}
      <Card className="divide-y divide-line p-0 text-sm">
        {!items.length && <p className="px-4 py-3 text-ink-muted">{filter === "all" ? "No matches in the checked files. Unobserved access is still unknown." : "No matches at this severity."}</p>}
        {items.slice(0, expanded ? undefined : 5).map((item, i) => (
          <details open={match(item) || undefined} className="group [overflow-wrap:anywhere]" key={item.check + item.reference + i}>
            <summary className="cursor-pointer flex items-center gap-3 px-4 py-3 hover:bg-raised/50">
              <Badge variant={severity[item.severity]} className="capitalize">{item.severity}</Badge>
              <span className="flex-1 min-w-0">
                <span className="block font-medium">{guidance[item.check][0]}</span>
                <span className="block mt-0.5 text-xs text-ink-muted">{item.runtime ? runtimeName[item.runtime] : "Project"} · {item.source}</span>
              </span>
              <ChevronRight size={14} className="group-open:rotate-90 shrink-0 text-ink-muted" />
            </summary>
            <div className="px-4 pb-4 space-y-2 leading-relaxed">
              <p>{item.hypothesis && <strong>Hypothesis. </strong>}{guidance[item.check][1]}</p>
              <p className="text-xs text-ink-muted">{layerName[item.layer]} · <SourceLink item={item} /> · #{item.reference.slice(0, 10)}
                {item.related && " and #" + item.related.slice(0, 10)}{item.revision && " · revision " + item.revision.slice(0, 10)}</p>
            </div>
          </details>
        ))}
      </Card>
      {items.length > 5 && <Button variant="ghost" size="sm" onClick={() => setExpanded(!expanded)}>{expanded ? "Show fewer" : "Show all " + items.length}</Button>}
    </section>
  );
}

function Declarations({ report }: { report: Health }) {
  return (
    <section id="mcp-declarations" className="space-y-3">
      <h3 className="font-semibold text-sm">MCP declarations</h3>
      <p className="text-xs text-ink-muted">Names, endpoints and arguments stay hidden. A matching ID indicates the same server name in this runtime. Actual tool availability and successful authentication are unknown.</p>
      {report.mcp.map(s => <Card key={s.runtime + s.layer} className="space-y-3 [overflow-wrap:anywhere]">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h4 className="text-sm font-medium">{runtimeName[s.runtime]} · {layerName[s.layer]}</h4>
            <code className="text-xs text-ink-muted">{s.path}</code>
          </div>
          <Badge variant={s.status === "parsed" || s.status === "missing" ? "default" : "warning"}>{s.truncated ? "Partial" : s.status}</Badge>
        </div>
        {s.servers.map(server => (
          <div id={serverAnchor(s.layer, server.id)} key={server.id} className="border-l-2 border-line pl-3 space-y-1 text-xs text-ink-muted target:border-accent scroll-mt-4">
            <div className="flex flex-wrap gap-2 items-center text-ink">
              <span className="font-medium text-sm">{transport[server.transport]}</span>
              <code>#{server.id.slice(0, 10)}</code>
              {server.disabled && <Badge>Disabled</Badge>}
              {server.invalid && <Badge variant="warning">Check syntax</Badge>}
              {server.credential && <Badge variant="warning">Review credentials</Badge>}
            </div>
            <p>Auth · {server.authentication.map(k => authName[k]).join(", ") || "Unknown"} · Revision {server.revision.slice(0, 10)}</p>
            {(server.allowedTools !== null || server.deniedTools !== null) && <p>Allow list · {server.allowedTools ?? "Unknown"} Deny list · {server.deniedTools ?? "Unknown"}</p>}
            {server.transport === "stdio" && <p>Project script · {server.dependency ?? "Unknown"}</p>}
          </div>
        ))}
        {s.status === "parsed" && !s.servers.length && <p className="text-xs text-ink-muted">No declarations in this scope.</p>}
      </Card>)}
    </section>
  );
}

export function ProjectHealth({ id }: { id: string }) {
  const query = useQuery({ queryKey: ["agentbase", id, "health"], queryFn: () => api.projectHealth(id), retry: false });
  const { hash } = useLocation();
  const loaded = !!query.data && !query.isError;
  useEffect(() => {
    if (loaded && (hash === "#mcp-declarations" || hash === "#configured-access")) {
      document.getElementById(hash.slice(1))?.scrollIntoView();
    }
  }, [id, hash, loaded]);
  if (query.isError) return <Card role="alert" className="space-y-2 text-sm">
    <p>Could not inspect configuration. The last scan may be stale.</p>
    <Button size="sm" variant="secondary" onClick={() => query.refetch()}>Retry health check</Button>
  </Card>;
  const report = query.data;
  if (!report) return <p role="status" className="text-sm text-ink-muted">Checking local declarations…</p>;
  return (
    <div className="space-y-6">
      <div className="space-y-2">
        <h2 className="font-semibold flex items-center gap-2"><ShieldCheck className="text-accent" size={18} />Configuration health</h2>
        <p className="text-sm text-ink-muted">Read from disk at {new Date(report.observedAt).toLocaleTimeString()}. No commands ran or servers were contacted.</p>
        {report.incomplete && <p className="flex gap-2 items-start text-sm text-ink-muted"><TriangleAlert size={16} className="mt-0.5 shrink-0 text-warning" />Some sources or settings could not be checked. Review scan gaps and unsupported values.</p>}
        <div className="flex flex-wrap gap-4 text-xs text-accent">
          <a className="hover:underline" href="#configured-access">Compare access</a>
          <a className="hover:underline" href="#mcp-declarations">Inspect MCP</a>
          <Link className="hover:underline" to="?view=history">Review changes</Link>
        </div>
      </div>
      <Findings report={report} />
      <AccessComparison key={id} id={id} report={report} />
      <Declarations report={report} />
    </div>
  );
}
