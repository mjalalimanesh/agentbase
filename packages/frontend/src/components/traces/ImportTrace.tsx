import { useState } from "react";
import { FileJson2, LockKeyhole } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import type { Batch } from "@/lib/traces";
import sample from "@/lib/examples/workflow.json";

export interface Selection { file: File | null; days: number }

export async function toBatch(project: string, { file, days }: Selection): Promise<Batch> {
  if (file && file.size > 384 * 1024) throw new Error("Choose a JSON file up to 384 KiB.");
  const document = file ? new TextDecoder("utf-8", { fatal: true }).decode(await file.arrayBuffer()) : JSON.stringify(sample);
  return { project, keepDays: days, document, reviewSensitive: true };
}

export function ImportTrace({ busy, error, onClose, onPreview }: {
  busy: boolean; error?: string; onClose: () => void; onPreview: (s: Selection) => void;
}) {
  const [file, setFile] = useState<File>();
  const [days, setDays] = useState(7);
  const large = file && file.size > 384 * 1024;
  return (
    <Dialog open onOpenChange={open => { if (!open && !busy) onClose(); }}>
      <DialogContent className="w-[calc(100vw-2rem)] bg-surface border-line max-w-lg max-h-[90dvh] overflow-y-auto space-y-5">
        <DialogHeader className="pr-4">
          <DialogTitle>Review a workflow trace</DialogTitle>
          <DialogDescription>Choose an AgentBase v1 JSON file containing only the observations you want to inspect.</DialogDescription>
        </DialogHeader>
        <label className="block text-sm font-medium space-y-2">
          <span className="flex gap-2 items-center"><FileJson2 size={16} />Trace file · up to 384 KiB</span>
          <input type="file" accept=".json,application/json" disabled={busy} aria-label="Trace file" className="w-full block border border-line rounded-lg px-3 py-2 text-xs text-ink-muted file:pr-3 file:text-ink file:font-semibold"
            onChange={e => setFile(e.target.files?.[0])} />
        </label>
        <label className="flex items-center justify-between gap-3 text-sm">
          Keep a new trace for
          <select className="bg-base border border-line rounded-lg text-sm p-2" value={days} disabled={busy}
            onChange={e => setDays(Number(e.target.value))}>
            <option value={1}>1 day</option><option value={7}>7 days</option><option value={30}>30 days</option>
          </select>
        </label>
        <div className="bg-base rounded-lg p-3 text-sm text-ink-muted space-y-2">
          <div className="flex items-center gap-2 text-ink font-medium"><LockKeyhole size={15} />Local inspection</div>
          <p>Preview sends the file to the local reader. It discards names, inputs, outputs and error text. Only identifiers, activity, measurements and security metadata can be saved.</p>
          <p>Review the projection before saving. Existing traces keep their original expiry.</p>
        </div>
        {(large || error) && <p className="text-sm text-danger" role="alert">{large ? "Choose a JSON file up to 384 KiB." : error}</p>}
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>Cancel</Button>
          <Button disabled={!file || large || busy} onClick={() => file && onPreview({ file, days })}>
            {busy ? "Inspecting…" : "Preview locally"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
