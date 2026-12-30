import { useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Trash2 } from "lucide-react";
import { api } from "@/lib/api";
import {
  layerName, type CodexField, type CodexValue, type EditableLayer, type EditDelta, type ProjectEdit, type RecoveryCopy,
  type SettingKey, type SettingsReport,
} from "@/lib/agentbase";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";

type Sources = SettingsReport["sources"];
type Props = { id: string; sources: Sources };
const valueText = (v: boolean | string | null | undefined) => v == null ? "Unset" : String(v);
export const fieldStyle = "mt-1.5 block w-full rounded-lg bg-base border border-line px-3 py-2 text-sm text-ink";

export function CodexImpact({ field, value }: { field: CodexField; value: CodexValue }) {
  const note = {
    "sandbox_workspace_write.network_access": value === "enabled"
      ? "This can allow outbound network connections in the workspace-write sandbox."
      : "Workspace commands that use the network may fail.",
    "features.hooks": value === "enabled"
      ? "Trusted hooks could execute commands. Review the hook sources first."
      : "Configured handlers may stop running. Managed policy may override this setting.",
    web_search: value === "live" ? "Live search can send queries to an external service." : "This changes the available web search mode.",
    approval_policy: value === "never" ? "Codex will not ask to escalate. Operations outside the sandbox can fail."
      : "Codex may ask for permission during a task.",
  };
  return <p className="border-l-2 border-warning pl-3 text-sm">{note[field as keyof typeof note]}</p>;
}

export function Change({ delta }: { delta: EditDelta }) {
  if (delta.kind === "hook") return (
    <div className="space-y-2 text-xs">
      <p className="font-medium text-sm">{delta.trigger} · {delta.matcher}</p>
      {(["before", "after"] as const).map(side => {
        const script = delta[side];
        return <div key={side}>
          <span className="capitalize text-ink-muted">{side}</span>
          {script ? <code className="block [overflow-wrap:anywhere]">{script.interpreter} · {script.path} · {script.base} · {script.revision?.slice(0, 10) ?? script.status}</code>
            : <span> · No handler</span>}
        </div>;
      })}
    </div>
  );
  return (
    <div className="flex flex-wrap items-center gap-2 text-sm">
      <code className="text-xs [overflow-wrap:anywhere]">{delta.key}</code>
      <span>{valueText(delta.before)} → {valueText(delta.after)}</span>
    </div>
  );
}

export function ReviewEdit({ id, edit, label, disabled, children }: {
  id: string; edit: ProjectEdit; label: string; disabled?: boolean; children?: ReactNode;
}) {
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const focused = edit.operation === "reconcile";
  const restoring = focused || edit.operation === "restore";
  const immediate = restoring || (edit.operation === "hook" && edit.change.action === "remove");
  const preview = useMutation({ mutationFn: (draft: ProjectEdit) => api.previewEdit(id, draft), gcTime: 0 });
  const apply = useMutation({
    mutationFn: ({ draft, token }: { draft: ProjectEdit; token: string }) => api.applyEdit(id, draft, token),
    gcTime: 0,
    onSuccess: () => { setOpen(false); preview.reset(); },
    onSettled: () => client.invalidateQueries({ queryKey: ["agentbase", id] }),
  });
  const plan = preview.data;
  const draft = preview.variables;
  function close() {
    if (apply.isPending || preview.isPending) return;
    setOpen(false);
    preview.reset();
  }
  return (
    <>
      <Button variant="secondary" size="sm" disabled={disabled || apply.isPending} onClick={() => {
        apply.reset();
        preview.reset();
        setOpen(true);
        if (immediate) preview.mutate(edit);
      }}>{label}</Button>
      <Dialog open={open} onOpenChange={value => { if (!value) close(); }}>
        <DialogContent className="w-[calc(100vw-2rem)] max-w-md max-h-[90dvh] overflow-y-auto space-y-4 bg-surface border border-line">
          <DialogTitle>{focused ? "Review selective undo" : plan ? "Review change" : restoring ? "Review restore" : "Edit configuration"}</DialogTitle>
          <DialogDescription>
            {focused ? "Undo just this change and preserve edits outside the setting or hook section. If the section also changed, undo is blocked."
              : plan ? "Check the destination and the exact change before confirming."
              : "Only existing project files can be changed. Previewing leaves the files untouched."}
          </DialogDescription>
          {plan ? (
            <div className="space-y-3 text-sm">
              <Card className="space-y-2 bg-base">
                <p className="font-medium">{layerName[plan.layer]}</p>
                <code className="block text-xs [overflow-wrap:anywhere]">{plan.path}</code>
                <Change delta={plan.delta} />
                <p className="text-xs text-ink-muted">Revision {plan.before.slice(0, 10)} → {plan.after.slice(0, 10)}</p>
              </Card>
              {plan.delta.kind === "codex" && <><p>Shared project file. Runtime trust and higher policy may change the result.</p><CodexImpact field={plan.delta.key} value={plan.delta.after} /></>}
              {plan.layer === "project" && plan.delta.kind !== "codex" && <p>Shared settings may affect teammates. A project local override may still take priority.</p>}
              {plan.delta.kind === "hook" && plan.delta.after && <p className="border-l-2 border-warning pl-3">
                This command may run automatically in Claude Code. Review the referenced script before saving. The session’s starting directory can differ from this project.
              </p>}
              {plan.delta.kind === "setting" && plan.delta.key === "disableAllHooks" && <p className="border-l-2 border-warning pl-3">
                This may {plan.delta.after ? "disable" : "re-enable"} commands, status lines and file suggestions in Claude Code. Managed policy may still apply.
              </p>}
              <p className="text-ink-muted">AgentBase saves a private copy of the entire file before replacing it. The file may contain secrets.</p>
            </div>
          ) : !immediate && children}
          {preview.isPending && <p role="status" className="text-sm">Checking the file…</p>}
          {(apply.error || preview.error) && <p className="text-sm text-danger" role="alert">{(apply.error || preview.error)?.message}</p>}
          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="secondary" disabled={apply.isPending || preview.isPending} onClick={close}>Cancel</Button>
            {plan && draft && !apply.isError
              ? <Button disabled={apply.isPending} onClick={() => apply.mutate({ draft, token: plan.token })}>
                  {apply.isPending ? "Saving…" : focused ? "Undo change" : restoring ? "Restore file" : "Apply change"}
                </Button>
              : <Button disabled={preview.isPending || disabled} onClick={() => { apply.reset(); preview.mutate(edit); }}>
                  {apply.isError || immediate ? "Refresh preview" : "Preview change"}
                </Button>}
          </div>
        </DialogContent>
      </Dialog>
    </>
  );
}

export function EditSetting({ id, setting, sources }: Props & { setting: SettingKey }) {
  const [selected, select] = useState<EditableLayer>("local");
  const [choice, choose] = useState<boolean>();
  const available = (["local", "project"] as const).filter(layer =>
    sources.some(s => layer === s.layer && s.status === "parsed"));
  const layer = available.includes(selected) ? selected : available[0];
  if (!layer) return null;
  const old = sources.find(s => s.layer === layer)?.values[setting];
  const value = choice ?? !old;
  return (
    <span className="ml-auto">
      <ReviewEdit id={id} edit={{ operation: "set", key: setting, layer, value }} label={"Edit " + setting}>
        <code className="text-sm">{setting}</code>
        <label className="block text-sm">
          Destination
          <select className={fieldStyle} value={layer}
            onChange={e => { choose(undefined); select(e.target.value as EditableLayer); }}>
            {available.map(l => <option key={l} value={l}>{layerName[l]}</option>)}
          </select>
        </label>
        <label className="block text-sm">
          New value · currently {valueText(old)}
          <select value={String(value)} className={fieldStyle} onChange={e => choose(e.target.value === "true")}>
            <option value="true">true</option>
            <option value="false">false</option>
          </select>
        </label>
      </ReviewEdit>
    </span>
  );
}

export function Recovery({ id, sources, codexRevision }: Props & { codexRevision?: string | null }) {
  const client = useQueryClient();
  const [deleting, setDeleting] = useState<RecoveryCopy>();
  const queryKey = ["agentbase", id, "backups"];
  const copies = useQuery({ queryKey, queryFn: () => api.backups(id), retry: false });
  const erase = useMutation({
    mutationFn: (backup: string) => api.deleteBackup(id, backup),
    onSettled: () => { setDeleting(undefined); return client.invalidateQueries({ queryKey }); },
  });
  return (
    <section aria-label="Recovery" className="space-y-3 text-sm">
      <h3 className="font-medium text-[1rem] text-ink">Recovery copies</h3>
      <p className="text-ink-muted">
        Up to 20 recent copies of the complete files stay on this machine. They are separate from history.
        Restore the entire file when its revision matches. If another field changed, preview an undo of just your change.
      </p>
      {copies.isError ? <p role="alert">Recovery copies unavailable. <Button variant="secondary" size="sm" onClick={() => copies.refetch()}>Retry</Button></p>
        : !copies.data ? <p role="status">Checking for copies…</p>
        : !copies.data.length && <p className="text-ink-muted">No recovery copies yet.</p>}
      {erase.isError && <p role="alert">{erase.error.message}</p>}
      {copies.data?.map(copy => {
        const available = (copy.delta.kind === "codex" ? codexRevision : sources.find(s => s.layer === copy.layer)?.revision) === copy.after;
        return (
          <Card key={copy.id} className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-medium">{copy.delta.kind === "codex" ? "Codex" : "Claude Code"} · {layerName[copy.layer]}</span>
              <span className="text-xs text-ink-muted">{new Date(copy.createdAt).toLocaleString()} · {copy.id.slice(0, 8)}</span>
            </div>
            <Change delta={copy.delta} />
            <div className="flex flex-wrap items-center gap-2">
              {available ? <ReviewEdit id={id} label="Preview restore"
                edit={{ operation: "restore", layer: copy.layer, backup: copy.id }} />
                : <>
                    <p className="text-xs text-ink-muted">File changed or unavailable. Restore blocked.</p>
                    <ReviewEdit id={id} label="Preview selective undo" edit={{ operation: "reconcile", layer: copy.layer, backup: copy.id }} />
                  </>}
              <Button variant="ghost" size="sm" className="ml-auto" onClick={() => setDeleting(copy)}>
                <Trash2 size={14} />Delete copy
              </Button>
            </div>
          </Card>
        );
      })}
      <ConfirmDialog open={!!deleting} onOpenChange={value => { if (!value) setDeleting(undefined); }}
        title="Delete recovery copy?" confirmLabel="Delete permanently"
        description={deleting && `Delete ${layerName[deleting.layer]} copy ${deleting.id.slice(0, 8)}? This cannot be undone. Your current file stays in place.`}
        loading={erase.isPending} onConfirm={() => { if (deleting) erase.mutate(deleting.id); }} />
    </section>
  );
}
