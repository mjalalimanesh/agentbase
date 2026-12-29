import { useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { ArrowUpRight, ChevronRight, ShieldCheck, TriangleAlert } from "lucide-react";
import { api } from "@/lib/api";
import { layerName, type CodexField, type Rule } from "@/lib/agentbase";
import { authName, runtimeName, type Health, type Finding, type HealthCheck } from "@/lib/health";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

const guidance: Record<HealthCheck, [string, string]> = {
  credential: ["Possible inline credential", "A value resembles a credential. Inspect it locally. If it is real, check who could read it, rotate it if exposed and use an environment reference where supported."],
  cleartext: ["Unencrypted remote MCP address", "A non-loopback address uses HTTP or WS. Data could travel without transport encryption. Verify the endpoint and use a protected transport."],
  malformedServer: ["Unsupported MCP declaration", "The transport or options could not be interpreted reliably. Check the server type, command and URL in the source."],
  overlappingName: ["MCP name in several layers", "Compare the declarations in each scope. Trust settings and runtime precedence may determine which one loads."],
  missingDependency: ["Script missing at project root", "Check the script path and runtime working directory. A file elsewhere may still resolve at launch."],
  unreadableDependency: ["Cannot verify script", "The target may be inaccessible, linked or too large. Check it locally before enabling the declaration."],
  permissionConflict: ["Competing permission rules", "The same rule text has multiple policies. Compare the matching layers and review any managed restrictions."],
  wideAllow: ["Broad allow rule", "The rule has no recognized restriction or uses a broad wildcard. Check whether a narrower tool pattern is sufficient."],
  unrestrictedSandbox: ["Full access declared", "Review the file layer that requests full access. Managed policy or a launch option can change the actual sandbox."],
  mixedModels: ["Multiple permission models", "A permission profile and legacy sandbox options were both found. Resolve the overlap before relying on either."],
  duplicateSkill: ["Duplicate skill content", "Two distinct skill files have identical bytes. Compare both sets of consumers before consolidating them."],
  brokenLink: ["Broken skill reference", "A link could not resolve. Check scan gaps in Skill sources for the affected path."],
  possibleInstructionConflict: ["Possible instruction conflict", "Opposing always and never lines share the same wording. Review their context and scope. One source may override the other."],
};

const severity = { high: "danger", medium: "warning", low: "default" } as const;
const transport = { tls: "TLS URL", cleartext: "Cleartext URL", stdio: "Local command", loopback: "Loopback URL", unknown: "Unknown transport" };
const serverAnchor = (layer: string, id: string) => "server-" + layer + "-" + id;

function SourceLink({ item }: { item: Finding }) {
  const label = <>{item.source} <ArrowUpRight className="inline" size={13} /></>;
  const style = "text-accent hover:underline";
  if (item.family === "mcp") return <a href={"#" + serverAnchor(item.layer, item.reference)} className={style}>{label}</a>;
  const view = { skills: "sources", hooks: "hooks", settings: "settings", instructions: "overview" }[item.family];
  return <Link className={style} to={"?view=" + view + (item.runtime === "codex" ? "&runtime=codex" : "")}>{label}</Link>;
}

function Findings({ report }: { report: Health }) {
  const [filter, setFilter] = useState("all");
  const [expanded, setExpanded] = useState(false);
  const items = report.findings.filter(f => filter === "all" || f.severity === filter);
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
      {report.truncated && <p className="text-xs text-ink-muted">Showing the first 300 findings by severity.</p>}
      <Card className="divide-y divide-line p-0 text-sm">
        {!items.length && <p className="px-4 py-3 text-ink-muted">{filter === "all" ? "No matches in the checked files. Unobserved access is still unknown." : "No matches at this severity."}</p>}
        {items.slice(0, expanded ? undefined : 5).map((item, i) => (
          <details className="group [overflow-wrap:anywhere]" key={item.check + item.reference + i}>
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

const sourceClass = "block text-accent mt-1 text-xs hover:underline";
function Access({ report }: { report: Health }) {
  const policies = (...tools: Rule["tool"][]) => {
    const rules = report.claude.sources.flatMap(s => s.rules).filter(r => tools.includes(r.tool));
    const policies = ["deny", "ask", "allow"].flatMap(p => {
      const count = rules.filter(r => r.policy === p).length;
      return count ? [count + " " + p] : [];
    });
    return policies.join(" · ") || "Unknown";
  };
  const field = (key: CodexField) => {
    const f = report.codex.resolutions.find(r => r.key === key);
    if (!f?.value || !f.winner) return "Unknown";
    return f.value + " (" + layerName[f.winner].toLowerCase() + (f.incomplete ? ", partial" : "") + ")";
  };
  const hooks = (runtime: keyof typeof runtimeName) => {
    const sources = report.hooks.filter(s => s.runtime === runtime);
    const count = sources.reduce((n, s) => n + s.handlers, 0);
    const commands = sources.reduce((n, s) => n + s.commands, 0);
    const disabled = report.claude.resolutions.find(r => r.key === "disableAllHooks")?.value;
    return <>{count} handler{count === 1 ? "" : "s"} · {commands} command{commands === 1 ? "" : "s"}
      <span className="block text-xs text-ink-muted mt-1">{runtime === "codex" ? "Feature · " + field("features.hooks") : "Disable all · " + (disabled ?? "Unknown")}</span>
      <Link to="?view=hooks" className={sourceClass}>Inspect hooks</Link></>;
  };
  const servers = (runtime: keyof typeof runtimeName) => {
    const list = report.mcp.filter(s => s.runtime === runtime).flatMap(s => s.servers);
    const auth = [...new Set(list.flatMap(s => s.authentication))].map(k => authName[k]);
    return <>{list.length} MCP declaration{list.length === 1 ? "" : "s"}
      <span className="block text-xs text-ink-muted mt-1">Auth · {auth.join(", ") || "Unknown"}</span>
      <a href="#mcp-declarations" className={sourceClass}>Inspect sources</a></>;
  };
  const setting = (content: ReactNode, runtime: keyof typeof runtimeName) => <>{content}
    <Link className={sourceClass} to={"?view=settings&runtime=" + runtime}>View settings</Link></>;
  const rows: [string, ReactNode, ReactNode][] = [
    ["Filesystem", setting(<>Read · {policies("read")}<br />Write · {policies("edit")}</>, "claude-code"),
      setting(field("default_permissions") === "Unknown" ? field("sandbox_mode") : field("default_permissions"), "codex")],
    ["Network", setting(policies("network"), "claude-code"), setting(<>Workspace · {field("sandbox_workspace_write.network_access")}<br />Search · {field("web_search")}</>, "codex")],
    ["Shell approvals", setting(policies("shell"), "claude-code"), setting(field("approval_policy"), "codex")],
    ["Tools and auth", servers("claude-code"), servers("codex")],
    ["Hooks", hooks("claude-code"), hooks("codex")],
  ];
  return (
    <section className="space-y-3" id="configured-access">
      <h3 className="text-sm font-semibold">Configured access</h3>
      <p className="text-xs leading-relaxed text-ink-muted">Claude Code counts matching rule types across layers. Codex shows selected file values. Runtime flags, trust and managed policies can change the result.</p>
      <Card className="divide-y divide-line p-0 text-sm">
        <div className="hidden sm:grid grid-cols-[0.8fr_1fr_1fr] p-4 font-medium gap-3 bg-raised/40">
          <span>Capability</span><span>Claude Code</span><span>Codex</span>
        </div>
        {rows.map(([name, a, b]) => <div key={name} className="grid grid-cols-2 sm:grid-cols-[0.8fr_1fr_1fr] p-4 gap-3 [overflow-wrap:anywhere]">
          <h4 className="font-medium col-span-2 sm:col-span-1">{name}</h4>
          <div><strong className="block sm:hidden text-xs text-ink-muted mb-1">Claude Code</strong>{a}</div>
          <div><strong className="block sm:hidden text-xs text-ink-muted mb-1">Codex</strong>{b}</div>
        </div>)}
      </Card>
      <details className="text-xs leading-relaxed text-ink-muted">
        <summary className="cursor-pointer font-medium text-ink">What can this comparison establish?</summary>
        <p className="mt-2">Configured means declared in a file. Availability needs a separate check. A loaded resource needs runtime confirmation. Invocation and completion require separate events. Hypotheses are inferred. Gaps and unsupported values remain unknown. <Link to="?view=activity" className="text-accent hover:underline">Check observed activity</Link></p>
      </details>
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
      <Access report={report} />
      <Declarations report={report} />
    </div>
  );
}
