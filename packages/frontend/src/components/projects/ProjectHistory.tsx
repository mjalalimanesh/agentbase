import { Link, useSearchParams } from "react-router-dom";
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Camera, GitCompareArrows, GitFork, Trash2 } from "lucide-react";
import { runtimeName, factName, factValue } from "@/lib/health";
import { layerName } from "@/lib/agentbase";
import { api } from "@/lib/api";
import type { Comparison, Inventory, ResourceRef, Snapshot } from "@/lib/agentbase";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";

const format = (time: number) => new Date(time).toLocaleString();
const shortTime = (time: number) => new Date(time).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" });
const labels = {
  newlyObserved: "Newly observed",
  noLongerObserved: "No longer observed",
  possibleMove: "Possible move",
  contentChanged: "Content changed",
  consumersChanged: "Agent paths changed",
  layoutChanged: "Folders changed",
};

export function Differences({ comparison, scan }: { comparison: Comparison; scan?: Inventory }) {
  const byId = new Map(scan?.skills.map(s => [s.resource.id, s.resource.source]));
  const reference = (item: ResourceRef) => (
    <code className="text-xs text-ink-muted [overflow-wrap:anywhere]">
      {byId.get(item.id) ?? `Source ${item.id.slice(0, 12)}`} · {item.revision.slice(0, 12)}
    </code>
  );
  return (
    <section className="space-y-3" aria-live="polite">
      <h3 className="text-sm font-medium">{format(comparison.beforeAt)} → {format(comparison.afterAt)}</h3>
      {comparison.incomplete && (
        <p className="border-l-2 border-warning pl-3 text-sm text-ink-muted">Coverage is incomplete. A missing file may have been skipped during a scan.</p>
      )}
      {!comparison.permissionChanges && <p className="text-xs text-ink-muted">Permission comparison unavailable for this snapshot.</p>}
      {comparison.permissionChanges?.map(({ rule, added, reviewExpansion }) => (
        <Card key={rule.id + rule.layer + rule.policy} className="space-y-2 text-sm">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-medium">{added ? "Added" : "Removed"} {rule.policy} rule · {rule.tool}</span>
            {reviewExpansion && <Badge variant="warning">Review possible permission expansion</Badge>}
          </div>
          <p className="text-xs text-ink-muted">Claude Code · {layerName[rule.layer]} · Rule #{rule.id.slice(0, 10)}</p>
        </Card>
      ))}
      {!comparison.configurationChanges && <p className="text-xs text-ink-muted">Configuration comparison unavailable for this snapshot.</p>}
      {comparison.configurationChanges?.map(({ id, before, after, executable, reviewExpansion }) => {
        const item = (after ?? before)!;
        return (
          <Card key={id} className="space-y-2 text-sm [overflow-wrap:anywhere]">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-medium">{factName(item.detail)}</span>
              {executable && <Badge variant="warning">Review executable hook change</Badge>}
              {reviewExpansion && <Badge variant="warning">Review possible permission expansion</Badge>}
            </div>
            <p className="font-mono text-xs">{factValue(before)} → {factValue(after)}</p>
            <p className="text-xs text-ink-muted">{runtimeName[item.runtime]} · {layerName[item.layer]} · Source #{id.slice(0, 10)}</p>
          </Card>
        );
      })}
      {!comparison.changes.length && !comparison.permissionChanges?.length && !comparison.configurationChanges?.length && <p className="text-sm text-ink-muted">No changes observed.</p>}
      {comparison.changes.map((c, index) => (
        <Card key={index} className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <h4 className="font-medium text-sm">{labels[c.kind]}</h4>
            {c.scriptsAdded && <Badge variant="warning">Scripts folder added</Badge>}
            {c.newConsumers.length > 0 && <Badge variant="warning">Review wider access</Badge>}
          </div>
          <div className="grid gap-1">
            {c.before && <div className="text-xs">Before · {reference(c.before)}</div>}
            {c.after && <div className="text-xs">After · {reference(c.after)}</div>}
          </div>
          {c.kind === "possibleMove" && <p className="text-xs text-ink-muted">The files had matching content. A rename is unconfirmed.</p>}
          <p className="text-xs text-ink-muted">Affected agents · {c.affected.join(", ")}</p>
          {!!c.newConsumers.length && <p className="text-xs text-ink-muted">New path matches · {c.newConsumers.join(", ")}</p>}
        </Card>
      ))}
    </section>
  );
}

function Compare({ id, scan, snapshots }: { id: string; scan: Inventory; snapshots: Snapshot[] }) {
  const [params] = useSearchParams();
  const requested = (key: string) => snapshots.find(s => s.id.toString() === params.get(key))?.id;
  const baseline = requested("from");
  const target = requested("to");
  const missing = (params.has("from") && !baseline) || (params.has("to") && !target);
  const [from, setFrom] = useState(baseline ?? snapshots[0].id);
  const [to, setTo] = useState<number | undefined>(target);
  const [show, setShow] = useState(!!baseline && !!target && baseline !== target);
  const compare = useQuery({
    queryKey: ["agentbase", id, "comparison", from, to ?? null],
    queryFn: () => api.compareSnapshots(id, from, to),
    enabled: !missing && show, retry: false, gcTime: 0, staleTime: Infinity,
  });
  if (missing) return <Card role="alert" className="text-sm space-y-2">
    <p>A linked snapshot is unavailable. The requested comparison cannot be shown.</p>
    <Link className="inline-block text-accent hover:underline" to="?view=history">Choose other snapshots</Link>
  </Card>;
  const selector = (label: string, value: number | undefined, onChange: (n: number) => void) => (
    <label className="space-y-1 min-w-0 text-sm text-ink-muted">
      {label}
      <select className="mt-2 w-full rounded-lg bg-base border border-line p-2 text-sm text-ink"
        disabled={compare.isFetching} value={value ?? 0}
        onChange={event => { setShow(false); onChange(Number(event.target.value)); }}>
        {label === "Compare with" && <option value={0}>Current files</option>}
        {snapshots.map(s => (
          <option key={s.id} value={s.id}>#{s.id} · {shortTime(s.observedAt)}{s.incomplete ? " · partial" : ""}{s.comparable ? " · worktree" : ""}</option>
        ))}
      </select>
    </label>
  );
  return (
    <>
      <Card className="grid gap-4 items-end lg:grid-cols-[1fr_1fr_auto]">
        {selector("Baseline", from, setFrom)}
        {selector("Compare with", to, n => setTo(n || undefined))}
        <Button variant="secondary" disabled={compare.isFetching || from === to} onClick={() => show ? void compare.refetch() : setShow(true)}>
          <GitCompareArrows size={15} />{compare.isFetching ? "Comparing…" : "Compare"}
        </Button>
      </Card>
      {show && compare.isError && <p role="alert" className="text-sm text-danger">{compare.error.message}</p>}
      {show && !compare.isFetching && compare.isSuccess && <Differences comparison={compare.data} scan={scan} />}
    </>
  );
}

export function ProjectHistory({ id, scan }: { id: string; scan: Inventory }) {
  const queryClient = useQueryClient();
  const [params] = useSearchParams();
  const queryKey = ["agentbase", id, "history"];
  const [worktree, setWorktree] = useState(false);
  const [through, setThrough] = useState<number | null>(null);
  const history = useQuery({ queryKey, queryFn: () => api.projectHistory(id), retry: false, staleTime: 0 });
  const refresh = () => Promise.all([queryKey, ["agentbase", id, "inbox"], ["agentbase", id, "activity"],
    ["agentbase", "inboxes"], ["agentbase", "notices"]].map(key => queryClient.invalidateQueries({ queryKey: key })));
  const capture = useMutation({
    mutationFn: (linked: boolean) => linked ? api.captureWorktree(id) : api.captureSnapshot(id),
    onSettled: () => setWorktree(false),
    onSuccess: async ({ inventory }) => {
      queryClient.setQueryData(["agentbase", id, "inventory"], { enabled: true, inventory, historySupported: true });
      await refresh();
    },
  });
  const erase = useMutation({
    mutationFn: (last: number) => api.purgeSnapshots(id, last),
    onSuccess: async () => {
      setThrough(null);
      capture.reset();
      await refresh();
    },
    onError: () => setThrough(null),
  });
  const snapshots = history.data ?? [];
  const busy = capture.isPending || erase.isPending || history.isFetching;
  const failure = history.error ?? capture.error ?? erase.error;
  return (
    <section className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="font-semibold">Project history</h2>
        <div className="flex flex-wrap gap-2">
          <Button variant="ghost" size="sm" disabled={busy || history.isError}
            onClick={() => { erase.reset(); setWorktree(true); }}>
            <GitFork size={15} />Save worktree snapshot
          </Button>
          <Button variant="secondary" size="sm" disabled={busy || history.isError}
            onClick={() => { erase.reset(); capture.mutate(false); }}>
            <Camera size={15} />{capture.isPending ? "Saving…" : "Save snapshot"}
          </Button>
        </div>
      </div>
      <p className="max-w-3xl text-sm text-ink-muted">
        Save project skill, settings, instruction, hook and MCP revisions, agent matches, selected permission values and scan gaps locally. File names, commands and credential values stay out of history.
        Only current paths can be shown. Up to 50 snapshots are kept for 30 days, with cleanup when history is used.
      </p>
      <p className="max-w-3xl text-xs text-ink-muted">
        For a comparison across linked Git checkouts on Linux, enable additional context in <Link className="underline" to="?view=activity">Activity</Link> and save a worktree snapshot in each project before the runs.
      </p>
      {history.isLoading && <p role="status" className="text-sm text-ink-muted">Loading history…</p>}
      {failure && <p role="alert" className="text-sm text-danger">
        {failure.message}{" "}
        {history.isError && <button className="underline" onClick={() => history.refetch()}>Retry history</button>}
      </p>}
      {capture.isSuccess && <p className="text-sm text-success" role="status">Saved snapshot #{capture.data.snapshot.id}.{capture.data.snapshot.comparable && " Worktree comparison enabled for this snapshot."}</p>}
      {erase.isSuccess && <p className="text-sm text-ink-muted" role="status">Deleted {erase.data.deleted} snapshot{erase.data.deleted === 1 ? "" : "s"}.</p>}
      {history.isSuccess && (!snapshots.length
        ? <Card className="text-sm text-ink-muted">No snapshots yet. Save one to compare it with a later scan.</Card>
        : <>
          <Compare key={JSON.stringify([snapshots.map(s => s.id), scan.observedAt, params.toString()])} id={id} scan={scan} snapshots={snapshots} />
          <div className="flex flex-wrap gap-3 justify-between items-center">
            <span className="text-xs text-ink-muted">{snapshots.length} saved · Last capture {format(snapshots[0].observedAt)}</span>
            <Button variant="ghost" size="sm" disabled={busy} onClick={() => setThrough(snapshots[0].id)}>
              <Trash2 size={14} />Delete history
            </Button>
          </div>
        </>
      )}
      <ConfirmDialog open={worktree} onOpenChange={v => { if (!capture.isPending) setWorktree(v); }}
        title="Save a worktree snapshot?"
        description="Alongside this project's snapshot, save repository-specific fingerprints so you can compare it with another linked checkout under the same trusted directory. Both projects need additional context enabled. Deleting the snapshot or disabling context here removes its comparison data."
        confirmLabel="Save for comparison" confirmVariant="primary" loading={capture.isPending}
        onConfirm={() => capture.mutate(true)} />
      <ConfirmDialog open={through !== null} onOpenChange={open => { if (!open && !erase.isPending) setThrough(null); }}
        title="Delete saved project history?" description={`Delete this project’s snapshots through #${through}. Linked inbox findings and reviews are also removed. This cannot be undone. Project files remain unchanged.`}
        confirmLabel="Delete snapshots" loading={erase.isPending}
        onConfirm={() => { if (through !== null) erase.mutate(through); }} />
    </section>
  );
}
