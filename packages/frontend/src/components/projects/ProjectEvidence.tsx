import { type ReactNode, lazy, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link, useSearchParams } from "react-router-dom";
import { BookOpen, Boxes, Inbox, Workflow } from "lucide-react";
import { ProjectContext } from "@/components/projects/ProjectContext";
import { ShieldCheck, Terminal, Activity, ChevronRight, FileCode2, History, Layers, ListTree, SlidersHorizontal, TriangleAlert } from "lucide-react";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";
import type { Inventory, ProjectSkill } from "@/lib/agentbase";
import { useAppStore } from "@/stores/app";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ProjectActivity } from "@/components/activity/ProjectActivity";
import { ProjectHealth } from "@/components/projects/ProjectHealth";
import { ProjectSettings } from "@/components/projects/ProjectSettings";
import { ProjectHooks } from "@/components/projects/ProjectHooks";
import { ProjectHistory } from "@/components/projects/ProjectHistory";

const ProjectTraces = lazy(() => import("@/components/traces/ProjectTraces"));
const ProjectInbox = lazy(() => import("@/components/inbox/ProjectInbox"));
const ProjectProfiles = lazy(() => import("@/components/profiles/ProjectProfiles"));

const gapMessages: Record<string, string> = {
  brokenLink: "Broken link",
  outsideScope: "Link outside project skill roots",
  invalidPath: "Unsupported path",
  invalidMetadata: "Invalid or unsupported metadata",
  unreadable: "Could not read file or directory",
  depthLimit: "Scan depth reached",
  sizeLimit: "File exceeds 1 MiB",
  cycle: "Circular directory link",
};

function ScanGaps({ scan }: { scan: Inventory }) {
  if (!scan.truncated && !scan.gaps.length) return null;
  return (
    <details className="group rounded-lg border border-warning/30 bg-warning/5 p-3 text-sm">
      <summary className="flex cursor-pointer items-center gap-2 font-medium text-ink">
        <TriangleAlert size={15} className="text-warning shrink-0" />
        {scan.truncated ? "Scan limit reached" : `${scan.gaps.length} scan gap${scan.gaps.length === 1 ? "" : "s"}`}
        <ChevronRight className="text-ink-muted group-open:rotate-90" size={14} />
      </summary>
      <p className="mt-3 text-xs text-ink-muted">The results are incomplete. Some files may be missing from this list.</p>
      <ul className="mt-2 space-y-2 max-h-56 overflow-auto">
        {scan.gaps.map((gap, index) => (
          <li key={index} className="flex flex-wrap justify-between gap-1 text-xs">
            <code className="[overflow-wrap:anywhere]">{gap.path || "Project"}</code>
            <span className="text-ink-muted">{gapMessages[gap.reason] ?? "Unknown gap"}</span>
          </li>
        ))}
      </ul>
    </details>
  );
}

function ConsumerPaths({ resource }: { resource: ProjectSkill["resource"] }) {
  const agents = useAppStore(s => s.agents);
  const paths = new Map<string, { shared: boolean; agents: string[] }>();
  for (const consumer of resource.consumers) {
    const group = paths.get(consumer.path) ?? { shared: consumer.shared, agents: [] };
    group.agents.push(agents.find(a => a.id === consumer.runtime)?.name ?? consumer.runtime);
    paths.set(consumer.path, group);
  }
  return (
    <ul className="space-y-3">
      {Array.from(paths, ([path, group]) => (
        <li key={path} className="border-l-2 border-line pl-3 space-y-1.5">
          <div className="flex flex-wrap gap-x-3 gap-y-1 text-ink-muted">
            <span>{group.shared ? "Shared" : "Agent-specific"}</span>
            <code className="[overflow-wrap:anywhere]">{path}</code>
          </div>
          <p className="text-sm leading-relaxed">{group.agents.join(", ")}</p>
        </li>
      ))}
    </ul>
  );
}

function Sources({ scan }: { scan: Inventory }) {
  const agents = useAppStore(s => s.agents);
  const [filter, setFilter] = useState("");
  const name = (id: string) => agents.find(a => a.id === id)?.name ?? id;
  const term = filter.toLowerCase().trim();
  const results = scan.skills.filter(({ resource }) =>
    resource.source.toLowerCase().includes(term) ||
    resource.consumers.some(c => [name(c.runtime), c.path, c.runtime].some(s => s.toLowerCase().includes(term)))
  );
  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="font-semibold">Skill sources</h2>
          <p className="text-sm text-ink-muted mt-1">
            One row per file. Paths show which agents may read it. Installation and activity are unknown.
          </p>
        </div>
        <Input className="sm:w-60" aria-label="Filter sources" placeholder="Filter by path or agent" value={filter}
          onChange={e => setFilter(e.target.value)} />
      </div>
      <ScanGaps scan={scan} />
      {results.length === 0 ? (
        <Card className="text-sm text-ink-muted">{term ? "No matching sources." : "No project skill files found."}</Card>
      ) : (
        <Card className="divide-y divide-line p-0">
          {results.map(({ resource: r, hasScripts, hasAssets, hasReferences }) => (
            <details key={r.id} className="group">
              <summary className="cursor-pointer flex items-center gap-3 px-4 py-3 hover:bg-raised/50">
                <FileCode2 size={17} className="shrink-0 text-accent" />
                <span className="min-w-0 flex-1">
                  <span className="block text-sm font-medium [overflow-wrap:anywhere]">{r.source.split("/").at(-2)}</span>
                  <code className="block text-xs text-ink-muted [overflow-wrap:anywhere]">{r.source}</code>
                </span>
                <Badge>{r.consumers.length} {r.consumers.length === 1 ? "agent" : "agents"}</Badge>
                <ChevronRight size={14} className="text-ink-muted group-open:rotate-90" />
              </summary>
              <div className="space-y-3 px-4 pb-4 pt-2 text-xs">
                <div className="flex flex-wrap gap-3 text-ink-muted">
                  <span>Revision <code title={r.revision}>{r.revision.slice(0, 12)}</code></span>
                  {hasScripts && <span>Scripts folder</span>}
                  {hasAssets && <span>Assets folder</span>}
                  {hasReferences && <span>References folder</span>}
                </div>
                <ConsumerPaths resource={r} />
                <Link className="block text-accent hover:underline" to={"?view=context&resource=" + r.id}>
                  Review bundle origin and pins · #{r.id.slice(0, 10)}
                </Link>
              </div>
            </details>
          ))}
        </Card>
      )}
    </div>
  );
}

export function ProjectEvidence({ id, children }: { id?: string; children: ReactNode }) {
  const [params, setParams] = useSearchParams();
  const inventory = useQuery({
    queryKey: ["agentbase", id, "inventory"],
    queryFn: () => api.projectInventory(id!),
    enabled: !!id,
    retry: false,
  });
  const result = inventory.data;
  if (!id || result?.enabled === false) return children;
  if (inventory.isError) return (
    <>
      <Card className="flex flex-wrap items-center justify-between gap-3 text-sm text-ink-muted">
        <span role="alert">AgentBase inventory unavailable. Showing the existing project scan.</span>
        <Button variant="secondary" size="sm" onClick={() => inventory.refetch()}>Retry inventory</Button>
      </Card>
      {children}
    </>
  );
  if (!result) return <div role="status" className="text-sm text-ink-muted">Checking project sources…</div>;
  const scan = result.inventory;
  const view = params.get("view");
  const items = [
    { id: "overview", label: "Overview", icon: Layers },
    { id: "activity", label: "Activity", icon: Activity },
    ...(result.historySupported ? [{ id: "traces", label: "Traces", icon: Workflow }] : []),
    ...(result.historySupported ? [{ id: "inbox", label: "Inbox", icon: Inbox }] : []),
    { id: "health", label: "Health", icon: ShieldCheck },
    { id: "context", label: "Context", icon: BookOpen },
    { id: "sources", label: "Skill sources", icon: ListTree },
    { id: "settings", label: "Settings", icon: SlidersHorizontal },
    { id: "hooks", label: "Hooks", icon: Terminal },
    ...(result.profilesSupported ? [{ id: "profiles", label: "Profiles", icon: Boxes }] : []),
    { id: "history", label: "History", icon: History },
  ];
  const selected = items.find(item => item.id === view)?.id ?? "overview";
  return (
    <>
      <nav aria-label="Project views" className="flex flex-wrap gap-x-4 border-b border-line">
        {items.map(item => (
          <button key={item.id} type="button" aria-current={item.id === selected ? "page" : undefined}
            className={cn("flex items-center gap-2 border-b-2 py-3 text-sm cursor-pointer",
              selected === item.id ? "border-accent text-ink font-medium" : "border-transparent text-ink-muted hover:text-ink")}
            onClick={() => setParams(item.id === "overview" ? {} : { view: item.id })}>
            <item.icon size={15} />{item.label}
          </button>
        ))}
      </nav>
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-ink-muted" role="status">
        <span>{scan.skills.length} distinct skill {scan.skills.length === 1 ? "file" : "files"} · {scan.workspace.worktreeId ? "Git worktree observed" : "Worktree unknown"}</span>
        <span>{inventory.isFetching ? "Scanning…" : `Scanned ${new Date(scan.observedAt).toLocaleString()}`}</span>
      </div>
      {selected === "overview" && <><ScanGaps scan={scan} />{children}</>}
      {selected === "activity" && (result.historySupported
        ? <ProjectActivity id={id} />
        : <p className="text-sm text-ink-muted">Local streams are unavailable on this platform.</p>)}
      {selected === "traces" && <Suspense fallback={<p role="status">Loading workflow traces…</p>}>
        <ProjectTraces key={id} id={id} />
      </Suspense>}
      {selected === "inbox" && <Suspense fallback={<p role="status">Loading inbox…</p>}>
        <ProjectInbox key={id} id={id} />
      </Suspense>}
      {selected === "health" && <ProjectHealth id={id} />}
      {selected === "context" && <ProjectContext key={id} id={id} />}
      {selected === "sources" && <Sources scan={scan} />}
      {selected === "hooks" && <ProjectHooks id={id} />}
      {selected === "settings" && <ProjectSettings id={id} />}
      {selected === "profiles" && <Suspense fallback={<p role="status">Loading profiles…</p>}>
        <ProjectProfiles key={id} id={id} runtimes={Object.keys(scan.presence)} />
      </Suspense>}
      {selected === "history" && (result.historySupported
        ? <ProjectHistory id={id} scan={scan} />
        : <p className="text-sm text-ink-muted">Private history is unavailable on this platform.</p>)}
    </>
  );
}
