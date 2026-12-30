import { useState, type ReactNode } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import type { Operation, Result } from "@/lib/profiles";
import { ProfileDialog, short } from "@/components/profiles/ProfileParts";
import { BatchDiff } from "@/components/projects/ChangeReview";
import { Button, type ButtonProps } from "@/components/ui/button";

export type ActionProps = { id: string; done: (result: Result) => void };
interface Props extends ActionProps {
  operation: Operation | { action: "undo"; profile: string };
  label: string; title: string; description: string; children?: ReactNode;
  confirm: string; variant?: ButtonProps["variant"]; disabled?: boolean;
}

export function ProfileAction({ id, operation, done, label, title, description, children, disabled, confirm, variant = "secondary" }: Props) {
  const [open, show] = useState(false);
  const [trusted, trust] = useState(false);
  const undo = operation.action === "undo" ? operation.profile : undefined;
  const prior = useQuery({
    queryKey: ["agentbase", id, "profiles", "revert", undo], queryFn: () => api.profileUndo(id, undo!),
    enabled: open && !!undo, retry: false, gcTime: 0, refetchOnWindowFocus: false,
  });
  const change = useMutation({
    mutationFn: (op: Operation) => api.changeProfile(id, op),
    onSuccess: result => { show(false); trust(false); done(result); },
  });
  function close() {
    show(false);
    trust(false);
    change.reset();
  }
  const revert = prior.data;
  const review = !!(operation.action === "assign" && operation.apply && children) ||
    (revert?.changes?.files.length ?? 0) > 0;
  return <>
    <Button size="sm" variant={variant} onClick={() => show(true)} disabled={disabled}>{label}</Button>
    {open && <ProfileDialog title={title} description={description} close={close} pending={change.isPending}>
      {children}
      {undo && (prior.isFetching ? <p role="status">Checking rollback…</p> : prior.error ?
        <p role="alert" className="text-sm text-warning">{prior.error.message}</p> : revert &&
        <div className="space-y-3 text-sm">
          <p>{revert.prior ? "Restore " + short(revert.prior.version.revision) + " for " + revert.prior.targets.join(", ")
            : "This will remove the current assignment."}</p>
          {revert.changes ? <BatchDiff plan={revert.changes} /> : <p>Only the local assignment changes.</p>}
          {!!revert.changes?.skipped.length && <p className="border-l-2 border-warning pl-3">
            Skipped files will keep their current state. The assignment will still revert. Review any remaining differences afterwards.
          </p>}
        </div>)}
      {review && <label className="flex gap-2 items-start text-sm">
        <input className="mt-1 accent-accent" type="checkbox" checked={trusted} onChange={e => trust(e.target.checked)} />
        I reviewed these changes and trust any local code they may enable.
      </label>}
      {change.error && <p role="alert" className="text-sm text-warning">{change.error.message}</p>}
      <div className="flex flex-wrap gap-2 justify-end">
        <Button disabled={change.isPending} variant="secondary" onClick={close}>Cancel</Button>
        <Button variant={variant === "danger" ? "danger" : "primary"}
          disabled={disabled || change.isPending || change.isError || (review && !trusted) || !!(undo && (prior.isFetching || prior.error || !revert))}
          onClick={() => change.mutate(operation.action === "undo" ? { ...operation, token: revert!.token } : operation)}>
          {change.isPending ? "Working…" : confirm}
        </Button>
      </div>
    </ProfileDialog>}
  </>;
}
