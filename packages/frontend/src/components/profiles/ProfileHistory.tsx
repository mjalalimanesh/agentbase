import { timeText } from "@/lib/activity";
import type { Detail, Version } from "@/lib/profiles";
import { ProfileAction, type ActionProps } from "@/components/profiles/ProfileAction";
import { Differences, short } from "@/components/profiles/ProfileParts";
import { fieldStyle } from "@/components/projects/SettingEditor";
import { Card } from "@/components/ui/card";

export function ProfileHistory({ id, done, detail, select, compare, setCompare }: ActionProps & {
  detail: Detail; select: (version: Version) => void; compare?: string; setCompare: (value?: string) => void;
}) {
  const { version, history, comparison, runs, assignment } = detail;
  const { profile } = version;
  return <div className="space-y-4 text-sm [overflow-wrap:anywhere]">
    <h3 className="font-semibold">Versions and assignment</h3>
    <div className="grid sm:grid-cols-2 gap-3">
      <label className="min-w-0">Viewing version
        <select className={fieldStyle} value={version.revision} onChange={e => select({ profile, revision: e.target.value })}>
          {history.map(row => <option key={row.number} value={row.version.revision}>
            v{row.number} · {short(row.version.revision)} · {timeText(row.savedAt)}
          </option>)}
        </select>
      </label>
      {history.length > 1 && <label className="min-w-0">Compare against
        <select className={fieldStyle} value={compare ?? ""} onChange={e => setCompare(e.target.value || undefined)}>
          <option value="">Choose a version</option>
          {history.filter(s => s.version.revision !== version.revision).map(row => <option key={row.number} value={row.version.revision}>
            v{row.number} · {short(row.version.revision)} · {timeText(row.savedAt)}
          </option>)}
        </select>
      </label>}
    </div>
    {comparison && <Card>
      <h4 className="font-medium">Changes from {short(compare!)} to {short(version.revision)}</h4>
      {detail.compared && <div className="text-xs mt-2 space-y-1">
        {detail.compared.name !== detail.manifest.name && <p>Name · {detail.compared.name} → {detail.manifest.name}</p>}
        {detail.compared.origin && detail.manifest.origin && <p>Release · {detail.compared.origin.release} → {detail.manifest.origin.release}</p>}
      </div>}
      <Differences rows={comparison} />
    </Card>}
    {assignment && <div className="flex items-center gap-2 flex-wrap">
      {assignment.rollback && <ProfileAction id={id} done={done} operation={{ action: "undo", profile }}
        label="Preview rollback" title="Revert the latest assignment?" confirm="Revert assignment"
        description="This restores the previous project selection and eligible file changes. It keeps all library versions." />}
      <ProfileAction id={id} done={done} operation={{ action: "detach", profile, stamp: assignment.stamp }}
        label="Detach" title="Detach from this project?" confirm="Detach profile" variant="danger"
        description="Remove the assignment and its history here. Files and protected recovery copies stay in place. You can still use the profile in other projects." />
    </div>}
    {runs.length > 0 ? <Card className="divide-y divide-line p-0">
      <p className="p-4 font-medium">Recorded operations · {runs.length}</p>
      {runs.map((run, i) => <div className="p-4 text-xs space-y-1" key={i}>
        <p><span className="font-medium capitalize">{run.action}</span> · {timeText(run.recordedAt)} · {short(run.version.revision)}</p>
        <p className="text-ink-muted">{run.action === "reverted" ? "Reversed fields" : "Differences at review"} · {run.differences}
          {" · "}{run.blocked} pending{run.set && " · Change set #" + run.set.slice(0, 8)}</p>
      </div>)}
    </Card> : <p className="text-ink-muted">No operations recorded in this project.</p>}
    <p className="text-xs text-ink-muted">Only assignments, applications, reverts and checks you record appear here. The latest 30 are kept.</p>
  </div>;
}
