import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useSearchParams } from "react-router-dom";
import { ChevronRight, FolderOpen, Pin, TriangleAlert } from "lucide-react";
import { layerName } from "@/lib/agentbase";
import { api } from "@/lib/api";
import type { ContextBundle, ContextDocument, ContextReport, Integrity, PinChange } from "@/lib/context";
import { useAppStore } from "@/stores/app";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Input } from "@/components/ui/input";

const choice = {
  preferred: "First nonempty file", shadowed: "Override takes priority",
  candidate: "Candidate", empty: "Empty", unknown: "Unknown priority",
};
const origin = { missing: "Origin unknown", git: "Git", registry: "Registry", local: "Local", other: "Other source" };
const checks = {
  matched: "matches", mismatch: "mismatch", unverified: "unverified", missing: "absent",
};
type Review = (path: string, change: PinChange) => void;
type AgentName = (id: string) => string;

function DocumentList({ files, name }: { files: ContextDocument[]; name: AgentName }) {
  const [missing, setMissing] = useState(false);
  const absent = files.filter(f => f.status === "missing").length;
  const rows = files.filter(f => missing || f.status !== "missing");
  return <section className="space-y-3">
    <div className="flex flex-wrap gap-2 items-center justify-between">
      <h3 className="font-semibold text-sm">Instructions, rules and memory</h3>
      {absent > 0 && <Button size="sm" variant="ghost" onClick={() => setMissing(!missing)}>
        {missing ? "Hide missing files" : "Show " + absent + " missing paths"}
      </Button>}
    </div>
    <Card className="p-0 divide-y divide-line text-sm">
      {!rows.length && <p className="px-4 py-3 text-ink-muted">No matching documents found.</p>}
      {rows.map(f => <div key={f.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 [overflow-wrap:anywhere]">
        <div className="flex-1 min-w-40">
          <p className="font-medium">{f.path}</p>
          <p className="text-xs text-ink-muted mt-1">{name(f.runtime)} · {layerName[f.layer]} · {f.family}
            {f.inferred && " · inferred path"} · #{f.id.slice(0, 10)}</p>
        </div>
        <div className="text-xs text-ink-muted sm:text-right">
          {f.status === "parsed" ? <><span className="text-ink">{choice[f.selection]}</span>
            <p className="mt-1">{f.bytes?.toLocaleString()} bytes · {f.revision
              ? <span title={f.revision}>revision {f.revision.slice(0, 10)}</span> : "metadata only"}</p>
          </> : <Badge variant={f.status === "missing" ? "default" : "warning"}>{f.status}</Badge>}
        </div>
      </div>)}
    </Card>
    <p className="text-xs text-ink-muted leading-relaxed">Codex checks the override before AGENTS.md at each listed level.
      Runtime trust, launch directory, extra sources and size limits may change which files load. Memory contents stay unread.</p>
  </section>;
}

function IntegrityLabel({ value, label }: { value: Integrity; label: string }) {
  return <Badge variant={value === "mismatch" ? "danger" : value === "matched" ? "success" : "default"}>
    {label} {checks[value]}
  </Badge>;
}

function needsReview(b: ContextBundle) {
  return b.integrity === "mismatch" || b.lockIntegrity === "mismatch";
}

function BundleRow({ b, name, review, expanded }: {
  b: ContextBundle; name: AgentName; review?: Review; expanded: boolean;
}) {
  const request = (approved: string | null) => review?.(b.path, { reference: b.id, approved, previous: b.pin });
  return <details open={expanded} className="group [overflow-wrap:anywhere]">
    <summary className="cursor-pointer flex flex-wrap gap-3 items-center px-4 py-3 hover:bg-raised/50">
      <FolderOpen className="text-accent shrink-0" size={16} />
      <span className="min-w-40 flex-1">
        <span className="block font-medium">{b.path}</span>
        <span className="block text-xs mt-1 text-ink-muted">
          {layerName[b.layer]} · {b.family} · {b.repository ?? origin[b.origin]}{b.version && " · " + b.version}
        </span>
      </span>
      <div className="flex gap-2 flex-wrap items-center">
        {b.partial && <Badge variant="warning">Partial scan</Badge>}
        {b.lockIntegrity !== "missing" && <IntegrityLabel value={b.lockIntegrity} label="Lock" />}
        <IntegrityLabel value={b.integrity} label="Pin" />
      </div>
      <ChevronRight className="shrink-0 group-open:rotate-90 text-ink-muted" size={14} />
    </summary>
    <div className="px-4 pb-4 pt-1 space-y-3 text-xs leading-relaxed">
      {needsReview(b) && <p className="text-danger">Files differ from a recorded reference. Review changes locally before updating a pin.</p>}
      <dl className="grid sm:grid-cols-[8rem_1fr] gap-1.5">
        <dt className="text-ink-muted">Potential agents</dt><dd>{b.consumers.map(name).join(", ") || "Unknown"}</dd>
        <dt className="text-ink-muted">Source</dt><dd>{origin[b.origin]} {b.repository}
          {b.originId && " · #" + b.originId.slice(0, 10)} · {b.commit ? "commit " + b.commit : "No commit identified"}</dd>
        <dt className="text-ink-muted">Manifests</dt><dd>{b.manifests.join(", ") || "None recognized"}</dd>
        <dt className="text-ink-muted">Exact bundle</dt>
        <dd>{b.digest ? <><code>{b.digest}</code> · {b.files} file{b.files === 1 ? "" : "s"}</> : "Unavailable for incomplete or empty trees"}</dd>
        {b.lockDigest && <><dt className="text-ink-muted">skills-lock.json</dt><dd><code>{b.lockDigest}</code></dd></>}
        {b.pin && <><dt className="text-ink-muted">Private pin</dt><dd><code>{b.pin.digest}</code> · {new Date(b.pin.observedAt).toLocaleString()}</dd></>}
      </dl>
      {!!b.dependencies.length && <div>
        <h4 className="font-medium">Declared dependencies</h4>
        <ul className="mt-1 space-y-1">
          {b.dependencies.map((d, i) => <li key={i}>
            {d.kind === "mcp" ? <Link to="?view=health#mcp-declarations" className="text-accent hover:underline">
              MCP #{d.name.slice(0, 10)} · {d.declared ? "Codex declaration found" : "No matching active declaration found"}
            </Link> : <>{d.kind} · {d.name} · {d.revision || "No exact version identified"}</>}
          </li>)}
        </ul>
      </div>}
      {b.partial && <p className="text-warning">Some entries or manifest fields could not be inspected. Symlinks, unreadable files and scan limits can prevent verification.</p>}
      {review && <div className="flex flex-wrap gap-2">
        {b.digest && b.integrity !== "matched" && <Button size="sm" variant="secondary" onClick={() => request(b.digest)}>
          <Pin size={13} />{b.pin ? "Review new pin" : "Review pin"}
        </Button>}
        {b.pin && <Button size="sm" variant="ghost" onClick={() => request(null)}>Remove pin</Button>}
      </div>}
    </div>
  </details>;
}

function Resources({ report, review }: { report: ContextReport; review: Review }) {
  const [params] = useSearchParams();
  const ref = params.get("resource");
  const [term, setTerm] = useState("");
  const [changed, setChanged] = useState(false);
  const agents = useAppStore(s => s.agents);
  const name = (id: string) => agents.find(a => a.id === id)?.name ?? id;
  const matches = (parts: string[]) => parts.some(p => p.toLowerCase().includes(term.trim().toLowerCase()));
  const files = report.documents.filter(f => matches([f.path, f.family, f.runtime, name(f.runtime)]));
  const mismatches = report.bundles.filter(needsReview).length;
  const bundles = report.bundles.filter(b => (!ref || b.id === ref) && (!changed || needsReview(b)) &&
    matches([b.path, b.family, b.repository ?? "", ...b.consumers, ...b.consumers.map(name)]))
    .sort((a, b) => Number(needsReview(b)) - Number(needsReview(a)));
  return <div className="space-y-5">
    <div className="flex flex-wrap gap-3 justify-between items-center">
      <div>
        <h2 className="font-semibold">Project context</h2>
        <p className="mt-1 text-xs text-ink-muted">Local observations · {new Date(report.observedAt).toLocaleString()}</p>
      </div>
      {!ref && <Input aria-label="Filter context" className="sm:w-64" value={term} placeholder="Filter by path, family or agent"
        onChange={e => setTerm(e.target.value)} />}
    </div>
    {report.gaps > 0 && <p className="text-sm text-warning flex gap-2 items-center"><TriangleAlert size={15} />
      {report.gaps} scan gaps. Some paths could not be inspected.</p>}
    {ref && <Link to="?view=context" className="block text-accent text-sm hover:underline">Show all context</Link>}
    {!ref && !changed && <DocumentList files={files} name={name} />}
    <section className="space-y-3">
      <div className="flex flex-wrap justify-between items-center gap-3">
        <h3 className="font-semibold text-sm">Skills and plugins · {bundles.length}</h3>
        {(changed || mismatches > 0) && !ref && <Button size="sm" variant="secondary" onClick={() => setChanged(!changed)}>
          {changed ? "Show all resources" : "Review mismatches · " + mismatches}
        </Button>}
      </div>
      <p className="text-xs text-ink-muted leading-relaxed">The project lock uses normalized files. A private pin records exact file bytes for this workspace.
        A match cannot establish publisher identity, installation or use.</p>
      {report.lockStatus !== "parsed" && report.lockStatus !== "missing" && <p className="text-sm text-warning">Unsupported or unreadable skills-lock.json. Lock checks are unavailable.</p>}
      <Card className="p-0 divide-y divide-line text-sm">
        {!bundles.length && <p className="px-4 py-3 text-ink-muted">No matching bundles found.</p>}
        {bundles.map(b => <BundleRow key={b.id} b={b} name={name} expanded={b.id === ref} review={report.pinSupported ? review : undefined} />)}
      </Card>
      {Object.entries(report.orphanPins).map(([reference, previous]) =>
        <Card key={reference} className="text-sm flex flex-wrap gap-2 items-center justify-between">
          <span>Pinned bundle #{reference.slice(0, 10)} was absent from this scan.</span>
          <Button size="sm" variant="secondary" onClick={() => review("#" + reference, { reference, previous, approved: null })}>Remove pin</Button>
        </Card>)}
    </section>
  </div>;
}

export function ProjectContext({ id }: { id: string }) {
  const queryKey = ["agentbase", id, "context"];
  const client = useQueryClient();
  const query = useQuery({ queryKey, queryFn: () => api.projectContext(id), retry: false });
  const [review, setReview] = useState<{ path: string; change: PinChange } | null>(null);
  const update = useMutation({
    mutationFn: (change: PinChange) => api.updatePin(id, change),
    onSettled: async () => {
      setReview(null);
      await client.invalidateQueries({ queryKey });
    },
  });
  if (query.isError) return <Card role="alert" className="space-y-3 text-sm">
    <p>Could not inspect project context.</p>
    <Button variant="secondary" size="sm" onClick={() => query.refetch()}>Retry context scan</Button>
  </Card>;
  if (!query.data) return <p role="status" className="text-sm text-ink-muted">Checking context and bundle files…</p>;
  const approved = review?.change.approved;
  return <>
    {update.isError && <p role="alert" className="text-sm text-danger">{update.error.message}</p>}
    <Resources report={query.data} review={(path, change) => { update.reset(); setReview({ path, change }); }} />
    <ConfirmDialog open={!!review} onOpenChange={open => { if (!open && !update.isPending) setReview(null); }}
      title={approved ? "Pin these exact files?" : "Remove this private pin?"}
      description={<span className="block space-y-2 [overflow-wrap:anywhere]">
        <strong className="block text-ink">{review?.path}</strong>
        {review?.change.previous && <span className="block">Previous digest <code>{review.change.previous.digest}</code></span>}
        {approved && <span className="block">Reviewed digest <code>{approved}</code></span>}
        <span className="block">Only the local reference for this workspace changes. Bundle files and project locks stay untouched.</span>
      </span>}
      loading={update.isPending} confirmLabel={approved ? "Save pin" : "Remove pin"}
      confirmVariant={approved ? "primary" : "danger"} onConfirm={() => review && update.mutate(review.change)} />
  </>;
}
