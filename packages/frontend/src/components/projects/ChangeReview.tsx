import type { BatchPreview, ChangeSet, FileChange } from "@/lib/changes";
import { filePath } from "@/lib/changes";
import { Change, CodexImpact } from "@/components/projects/SettingEditor";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";

const skipped = {
  unchanged: "Already configured", alreadyPrior: "Already at the prior revision",
  untouched: "No outstanding change", diverged: "Same field changed or replacement uncertain. Review manually.",
  unavailable: "File unavailable or unsupported. Review manually.",
};
const outcomes = {
  unfinished: "Unfinished · check recovery", applied: "Applied", rolledBack: "Rolled back", attention: "Needs attention",
};
const progress = {
  untouched: "No write recorded", installing: "Write uncertain", installed: "Changed",
  restoring: "Rollback uncertain", restored: "Restored",
};
const current = {
  prior: "Matches prior revision", applied: "Matches written revision", changed: "Different revision now", unavailable: "Unavailable now",
};

export function FileDiff({ file, impact }: { file: FileChange; impact?: boolean }) {
  return <div className="space-y-2 text-sm [overflow-wrap:anywhere]">
    <div className="flex flex-wrap gap-2 items-center">
      <code className="font-medium">{filePath[file.destination]}</code>
      {file.selective && <Badge variant="accent">Selective undo</Badge>}
    </div>
    <p className="text-xs text-ink-muted">{file.destination === "local" ? "Project local" : "Shared project"} · {file.before.slice(0, 10)} → {file.after.slice(0, 10)}</p>
    {file.changes.map((delta, i) => <div className="space-y-1" key={i}>
      <Change delta={delta} />
      {impact && delta.kind === "codex" && <CodexImpact field={delta.key} value={delta.after} />}
      {impact && delta.kind === "setting" && delta.key === "disableAllHooks" &&
        <p className="border-l-2 border-warning pl-3">This may {delta.after ? "disable" : "enable"} automatic commands and status lines. Review the hook sources.</p>}
    </div>)}
  </div>;
}

export function BatchDiff({ plan }: { plan: BatchPreview }) {
  return <div className="space-y-3 text-sm">
    {plan.files.map(file => <Card className="bg-base" key={file.destination}><FileDiff file={file} impact /></Card>)}
    {plan.skipped.map(item => <div key={item.destination} className="space-y-1 text-xs [overflow-wrap:anywhere]">
      <code>{filePath[item.destination]}</code>
      <p className={["diverged", "unavailable"].includes(item.reason) ? "text-warning" : "text-ink-muted"}>Skipped · {skipped[item.reason]}</p>
    </div>)}
    {plan.files.length ? <p className="text-ink-muted leading-relaxed">Shared changes may affect teammates. Local overrides and runtime policy can change the result.
      AgentBase saves private copies of the affected files, which can contain secrets. Each file is replaced separately.</p>
      : <p>No eligible file changes.</p>}
  </div>;
}

export function Outcome({ record }: { record: ChangeSet }) {
  return <Badge variant={record.outcome === "applied" ? "success" : record.outcome === "rolledBack" ? "default" : "warning"}>
    {outcomes[record.outcome]}
  </Badge>;
}

export function ChangeResult({ record }: { record: ChangeSet }) {
  return <div className="space-y-3 text-sm">
    <div className="flex items-center gap-2 flex-wrap">
      <Outcome record={record} />
      <span className="text-xs text-ink-muted">#{record.id.slice(0, 8)} · {new Date(record.createdAt).toLocaleString()}</span>
      {record.reverts && <span>Undo of #{record.reverts.slice(0, 8)}</span>}
      {record.profile && <span>Profile {record.profile.slice(0, 10)}</span>}
    </div>
    {record.files.map(file => <div key={file.destination} className="border-t border-line pt-3 space-y-2">
      <FileDiff file={file} />
      <p className="text-xs text-ink-muted">{progress[file.progress]} · {current[file.current]}</p>
    </div>)}
  </div>;
}
