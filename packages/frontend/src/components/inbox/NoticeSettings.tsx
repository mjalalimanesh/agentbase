import { useState } from "react";
import { Bell } from "lucide-react";
import type { Change, Preferences, Report } from "@/lib/inbox";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

const switches = [
  ["failures", "Failures"], ["blocked", "Blocked work"], ["security", "Security findings"],
  ["experimental", "Include experimental signals"], ["milestones", "Completed runs"],
] as const;
export const selectStyle = "w-full min-w-0 bg-surface text-sm rounded-lg border border-line px-3 py-2";
const time = (n: number) => [Math.floor(n / 60), n % 60].map(i => String(i).padStart(2, "0")).join(":");
const minutes = (s: string) => Number(s.slice(0, 2)) * 60 + Number(s.slice(3, 5));

export function NoticeSettings({ report, busy, submit }: { report: Report; busy: boolean; submit: (c: Change) => void }) {
  const [editing, set] = useState<Preferences>();
  const current = editing ?? report.preferences;
  const patch = (p: Partial<Preferences>) => set({ ...current, ...p });
  const { quiet } = current;
  return <Card className="p-0">
    <details className="text-sm">
      <summary className="p-4 flex items-center gap-2 cursor-pointer">
        <Bell size={15} className="text-ink-muted" />Notification settings
        <span className="ml-auto text-xs text-ink-muted">{report.preferences.enabled ? "On" : "Off"}</span>
      </summary>
      <fieldset disabled={busy} className="space-y-4 border-t border-line p-4">
        <p className="text-ink-muted">Show a count of eligible runtime findings in this app while the window is open. The preview omits project names and evidence. These choices apply only to this project.</p>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={current.enabled} onChange={e => patch({ enabled: e.target.checked })} className="accent-accent" />
          Show in-app notifications
        </label>
        <div className="grid gap-4 sm:grid-cols-2">
          <div className="space-y-2.5">
            {switches.map(([k, label]) => <label key={k} className="flex gap-2 items-center">
              <input type="checkbox" checked={current[k]} onChange={e => patch({ [k]: e.target.checked })} className="accent-accent" />
              {label}
            </label>)}
          </div>
          <div className="space-y-3">
            <label className="block">Minimum severity
              <select className={selectStyle + " mt-1.5"} value={current.minimum} onChange={e => patch({ minimum: e.target.value as Preferences["minimum"] })}>
                <option value="high">High only</option><option value="medium">Medium and high</option>
                <option value="low">All, including milestones</option>
              </select>
            </label>
            {current.milestones && current.minimum !== "low" && <p className="text-xs text-warning">Select all severities to include milestones.</p>}
            <label className="flex gap-2 items-center">
              <input type="checkbox" checked={!!quiet} className="accent-accent"
                onChange={e => patch({ quiet: e.target.checked ? { start: 1320, end: 420 } : null })} />
              Quiet hours in UTC
            </label>
            {quiet && <div className="grid grid-cols-2 gap-2">
              {(["start", "end"] as const).map(key => <label className="min-w-0 text-xs" key={key}>
                {key === "start" ? "From" : "Until"}
                <input className={selectStyle + " mt-1.5"} type="time" value={time(quiet[key])}
                  onChange={e => e.target.value && patch({ quiet: { ...quiet, [key]: minutes(e.target.value) } })} />
              </label>)}
            </div>}
            {quiet && quiet.start === quiet.end && <p className="text-xs text-warning">Choose distinct start and end times.</p>}
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" disabled={!editing || !!(quiet && quiet.start === quiet.end)}
            onClick={() => submit({ action: "preferences", stamp: report.preferenceStamp, preferences: current })}>Save preferences</Button>
          <Button variant="secondary" size="sm" onClick={() => { set(undefined); submit({ action: "reset", stamp: report.preferenceStamp }); }}>Reset to off</Button>
        </div>
      </fieldset>
    </details>
  </Card>;
}
