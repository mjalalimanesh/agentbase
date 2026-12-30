import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronRight, Trash2 } from "lucide-react";
import type { CodexReport, CodexValue, SettingKey, SettingsReport } from "@/lib/agentbase";
import type { BatchRequest, ChangeSet, Destination, FileEdit } from "@/lib/changes";
import { filePath } from "@/lib/changes";
import { api } from "@/lib/api";
import { choices, names } from "@/components/projects/CodexSettings";
import { BatchDiff, ChangeResult, Outcome } from "@/components/projects/ChangeReview";
import { fieldStyle } from "@/components/projects/SettingEditor";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";

type Props = { id: string; settings: SettingsReport; codex?: CodexReport };
type Field = {
  id: string; label: string; current: string; options: string[];
  change: (value: string) => FileEdit;
};

function fields(settings: SettingsReport, codex?: CodexReport): Record<Destination, Field[]> {
  const result: Record<Destination, Field[]> = { shared: [], local: [], codex: [] };
  const keys: SettingKey[] = ["showTurnDuration", "spinnerTipsEnabled", "disableAllHooks"];
  for (const { layer, status, values } of settings.sources) {
    if (layer === "user" || status !== "parsed") continue;
    const dest = layer === "local" ? "local" : "shared";
    for (const key of keys) {
      const current = String(values[key] ?? "unset");
      result[dest].push({
        id: dest + "-" + key, label: key, current,
        options: ["true", "false", "unset"].filter(option => option !== current),
        change: value => value === "unset" ? { kind: "unset", layer, key } : { kind: "set", layer, key, value: value === "true" },
      });
    }
  }
  for (const { editable, value, key } of codex?.resolutions ?? []) {
    if (!editable || !value || !choices[key]) continue;
    result.codex.push({
      id: "codex-" + key, label: names[key], current: value, options: choices[key].filter(option => option !== value),
      change: next => ({ kind: "codex", key, value: next as CodexValue }),
    });
  }
  return result;
}

export function ChangeSets({ id, settings, codex }: Props) {
  const client = useQueryClient();
  const [selected, setSelected] = useState<Record<string, string>>({});
  const [review, setReview] = useState<BatchRequest>();
  const [deleting, setDeleting] = useState<ChangeSet>();
  const byFile = fields(settings, codex);
  const changes = Object.values(byFile).flat().filter(f => f.options.includes(selected[f.id])).map(f => f.change(selected[f.id]));
  const key = ["agentbase", id, "changes"];
  const history = useQuery({ queryKey: key, queryFn: () => api.changeSets(id), retry: false });
  const preview = useMutation({ mutationFn: (request: BatchRequest) => api.previewChanges(id, request), gcTime: 0 });
  const apply = useMutation({
    mutationFn: ({ request, token }: { request: BatchRequest; token: string }) => api.applyChanges(id, request, token),
    onSuccess: record => { setReview(undefined); if (record.outcome === "applied") setSelected({}); },
    onSettled: () => client.invalidateQueries({ queryKey: ["agentbase", id] }),
    gcTime: 0,
  });
  const erase = useMutation({
    mutationFn: (record: ChangeSet) => api.deleteChanges(id, record.id),
    onSettled: () => { setDeleting(undefined); apply.reset(); return client.invalidateQueries({ queryKey: key }); },
  });
  const start = (request: BatchRequest) => {
    setReview(request);
    apply.reset();
    preview.mutate(request);
  };
  const busy = preview.isPending || apply.isPending || erase.isPending;
  const plan = preview.data;
  const records = history.data?.records || [];
  const needsAttention = records.filter(r => ["unfinished", "attention"].includes(r.outcome)
    && r.files.some(f => !["restored", "untouched"].includes(f.progress) && f.current !== "prior"));
  return <section className="space-y-4 text-sm">
    <div className="space-y-1">
      <h2 className="font-semibold text-[1rem] text-ink">Change sets</h2>
      <p className="text-ink-muted">Choose settings in one or more existing project files. Unsetting removes a declaration and can reveal an inherited value.</p>
    </div>
    {!!needsAttention.length && <a className="block text-warning hover:underline" href="#change-set-history">
      {needsAttention.length} incomplete change sets need review. Check the recovery records.
    </a>}
    <div className="grid gap-3 lg:grid-cols-3">
      {(Object.keys(byFile) as Destination[]).map(dest => <Card className="space-y-3 min-w-0" key={dest}>
        <p className="font-medium">{dest === "codex" ? "Codex" : "Claude Code"} · {dest === "local" ? "Local" : "Shared"}</p>
        <code className="block text-xs text-ink-muted [overflow-wrap:anywhere]">{filePath[dest]}</code>
        {byFile[dest].length ? byFile[dest].map(f =>
          <label className="block [overflow-wrap:anywhere]" key={f.id}>
            {f.label}
            <select aria-label={dest + " " + f.label} className={fieldStyle}
              value={f.options.includes(selected[f.id]) ? selected[f.id] : ""}
              onChange={e => setSelected({ ...selected, [f.id]: e.target.value })}>
              <option value="">Keep · {f.current}</option>
              {f.options.map(value => <option value={value} key={value}>{value === "unset" ? "Unset" : value}</option>)}
            </select>
          </label>) : <p className="text-ink-muted">No supported settings available in this file.</p>}
      </Card>)}
    </div>
    <div className="flex items-center flex-wrap gap-3">
      <Button disabled={!changes.length || busy} onClick={() => start({ action: "update", changes })}>Preview change set</Button>
      <Button variant="secondary" disabled={!changes.length || busy} onClick={() => setSelected({})}>Clear choices</Button>
    </div>
    {apply.data && <Card className="space-y-2" role="status">
      <h3 className="font-medium">Change set result</h3>
      <ChangeResult record={records.find(r => r.id === apply.data.id) ?? apply.data} />
    </Card>}
    <div id="change-set-history" className="space-y-3">
      <h3 className="text-[1rem] text-ink font-medium">Change set recovery</h3>
      <p className="text-ink-muted">Up to 16 change sets plus four recovery slots. Copies stay local until you delete them.
        Check each current revision before undoing a set. Changes made in another field can be kept.</p>
      {history.isError ? <p role="alert">Change sets unavailable. <Button size="sm" variant="secondary" onClick={() => history.refetch()}>Retry changes</Button></p>
        : !history.data ? <p role="status">Reading change sets…</p>
        : !records.length && <p className="text-ink-muted">No change sets yet.</p>}
      {!!history.data?.unreadable && <p className="text-warning">{history.data.unreadable} recovery records could not be verified.</p>}
      {erase.isError && <p role="alert">{erase.error.message}</p>}
      {records.map(record => <details className="group border rounded-lg border-line bg-surface" key={record.id}>
        <summary className="flex gap-3 items-center flex-wrap p-4 cursor-pointer">
          <Outcome record={record} />
          <span className="flex-1 min-w-32">#{record.id.slice(0, 8)} · {record.files.length} {record.files.length === 1 ? "file" : "files"}</span>
          <span className="text-xs text-ink-muted">{new Date(record.createdAt).toLocaleString()}</span>
          <ChevronRight size={14} className="group-open:rotate-90" />
        </summary>
        <div className="px-4 pb-4 space-y-3">
          <ChangeResult record={record} />
          <div className="flex gap-2 flex-wrap justify-between">
            <Button size="sm" variant="secondary" disabled={busy} onClick={() => start({ action: "restore", id: record.id })}>Preview recovery</Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => setDeleting(record)}><Trash2 size={13} />Delete set</Button>
          </div>
        </div>
      </details>)}
    </div>
    <Dialog open={!!review} onOpenChange={open => { if (!open && !busy) setReview(undefined); }}>
      <DialogContent className="w-[calc(100vw-2rem)] max-w-xl max-h-[90dvh] overflow-y-auto space-y-4 bg-surface border border-line">
        <DialogTitle>{review?.action === "update" ? "Review change set" : "Review recovery"}</DialogTitle>
        <DialogDescription>Only the listed changes will be applied. Check any skipped files before continuing.</DialogDescription>
        {preview.isPending ? <p role="status">Checking files…</p> : plan && <BatchDiff plan={plan} />}
        {(apply.error || preview.error) && <p role="alert" className="text-danger">{(apply.error || preview.error)?.message}</p>}
        <div className="flex justify-end flex-wrap gap-2">
          <Button variant="secondary" disabled={busy} onClick={() => setReview(undefined)}>Cancel</Button>
          {review && (apply.error || preview.error) ? <Button onClick={() => start(review)}>Review again</Button>
            : review && !!plan?.files.length && <Button disabled={busy} onClick={() => apply.mutate({ request: review, token: plan.token })}>
              {apply.isPending ? "Saving…" : review.action === "update" ? "Apply change set" : "Recover listed files"}
            </Button>}
        </div>
      </DialogContent>
    </Dialog>
    <ConfirmDialog open={!!deleting} onOpenChange={open => { if (!open) setDeleting(undefined); }}
      title="Delete this recovery record?" confirmLabel="Delete set permanently"
      description={deleting && "This deletes the protected copies and record for #" + deleting.id.slice(0, 8) + ". The current files stay in place."}
      onConfirm={() => deleting && erase.mutate(deleting)} loading={erase.isPending} />
  </section>;
}
