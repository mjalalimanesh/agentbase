import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useSearchParams } from "react-router-dom";
import { ArrowLeft, ArrowRight, ChevronRight, FileJson2, GitFork, RefreshCw, Trash2, Workflow } from "lucide-react";
import { api } from "@/lib/api";
import type { Index, Preview, Summary } from "@/lib/traces";
import { timeText } from "@/lib/activity";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { ImportTrace, toBatch, type Selection } from "@/components/traces/ImportTrace";
import { formats, plural, short } from "@/components/traces/display";
import { TraceViewer } from "@/components/traces/TraceViewer";

function TraceList({ index, select, example, upload, busy }: {
  index: Index; select: (id: string) => void; example: () => void; upload: () => void; busy: boolean;
}) {
  return <>
    <header className="flex gap-3 flex-wrap items-center justify-between">
      <div>
        <h2 className="text-lg font-semibold">Workflow traces</h2>
        <p className="text-sm text-ink-muted mt-1">Follow work between agents and inspect each handoff.</p>
      </div>
      <div className="flex flex-wrap gap-2 items-center">
        {!!index.records.length && <Button variant="secondary" size="sm" disabled={busy} onClick={example}>Open example</Button>}
        <Button size="sm" onClick={upload} disabled={busy}><FileJson2 size={15} />Review file</Button>
      </div>
    </header>
    {index.records.length ? <Card className="divide-y divide-line p-0 overflow-hidden">
      {index.records.map(row => (
        <button key={row.id} className="w-full cursor-pointer text-left px-4 py-4 hover:bg-raised flex items-center gap-4" onClick={() => select(row.id)} disabled={busy}>
          <Workflow size={18} className="text-ink-muted hidden sm:block" />
          <div className="flex-1 flex flex-wrap items-center gap-x-5 gap-y-2 text-xs text-ink-muted">
            <div className="mr-auto space-y-1">
              <p className="text-ink text-sm font-semibold">{row.sources.map(s => formats[s]).join(" · ") || "External observations"}</p>
              <p>{short(row.id)} · Saved {timeText(row.updatedAt)}</p>
            </div>
            <span>{plural(row.spans, "span")}</span>
            <span className={row.failures ? "text-danger" : ""}>{plural(row.failures, "failure")}</span>
            <span className={row.incidents ? "text-warning" : ""}>{plural(row.incidents, "incident")}</span>
            <span>{plural(row.gaps, "gap")}</span>
          </div>
          <ChevronRight size={17} className="shrink-0 text-ink-dim" />
        </button>
      ))}
    </Card> : (
      <Card className="py-10 px-5 sm:px-9 flex flex-wrap items-center gap-x-16 gap-y-7">
        <div className="max-w-md space-y-4">
          <div className="flex gap-2 items-center text-xs text-ink-muted"><GitFork size={16} />Synthetic example</div>
          <h3 className="text-xl font-semibold">Investigate a failed workflow</h3>
          <p className="text-sm text-ink-muted leading-relaxed">Follow 12 spans across the Agents SDK and LangSmith. Find two failed attempts, inspect a new network grant and see where evidence ends.</p>
          <Button variant="secondary" size="sm" onClick={example} disabled={busy}>Open example<ArrowRight size={14} /></Button>
        </div>
        <svg className="flex-1 min-w-52 max-w-xs mx-auto" aria-hidden="true" viewBox="0 0 286 128" fill="none" strokeWidth={1.7}>
          <path stroke="var(--line-strong)" d="M27 64H62Q77 64 77 49V36Q77 21 92 21H166M77 49V92Q77 107 92 107H166M77 64H166" />
          <path stroke="var(--line-strong)" strokeDasharray="4 4" d="M166 107H260" />
          <path stroke="var(--danger)" d="M166 64H260" />
          {[[27,64],[166,21],[166,64],[166,107],[260,107],[260,64]].map(([x,y],i) =>
            <circle key={i} cx={x} cy={y} r={12} fill="var(--surface)" strokeDasharray={i === 4 ? "4 3" : ""}
              stroke={i === 5 ? "var(--danger)" : i === 0 ? "var(--accent)" : "var(--ink-dim)"} />)}
          <circle cx="27" cy="64" r={5} fill="var(--accent)" />
          <path stroke="var(--danger)" d="m255 59 10 10m0-10-10 10" />
        </svg>
      </Card>
    )}
    <p className="text-xs text-ink-muted">{index.records.length} of {index.capacity} traces saved locally. Imported evidence stays separate from live activity and notifications.</p>
  </>;
}

type Draft = { selection: Selection; preview: Preview };
const key = (id: string) => ["agentbase", id, "traces"];

function Workspace({ id, index, refresh }: { id: string; index: Index; refresh: () => void }) {
  const [params, setParams] = useSearchParams();
  const [dialog, setDialog] = useState<"file" | "delete" | "save">();
  const [draft, setDraft] = useState<Draft>();
  const [retrySelection, setRetrySelection] = useState<Selection>();
  const [deleting, setDeleting] = useState<Summary>();
  const client = useQueryClient();
  const selectedId = params.get("trace");
  const record = selectedId && index.records.find(r => r.id === selectedId);
  const detail = useQuery({
    queryKey: [...key(id), index.project, selectedId, record && record.revision],
    queryFn: () => api.trace(id, index.project, selectedId!), enabled: !!record && !draft,
    retry: false, gcTime: 0,
  });
  const select = (trace?: string) => setParams(trace ? { view: "traces", trace } : { view: "traces" });
  const [error, setError] = useState<string>();
  const inspect = useMutation({
    gcTime: 0,
    mutationFn: async (selection: Selection) => {
      const preview = await api.previewTrace(id, await toBatch(index.project, selection));
      return { selection, preview };
    },
    onSuccess: async result => {
      // A second tab may already have saved the same import.
      if (result.preview.change === "replay") await client.invalidateQueries({ queryKey: key(id) });
      setDraft(result);
      setRetrySelection(undefined);
      setDialog(undefined);
    },
    onError: e => setError(e.message),
  });
  const save = useMutation({
    gcTime: 0,
    mutationFn: async () => {
      if (!draft) throw new Error("Choose a trace first.");
      const batch = await toBatch(index.project, draft.selection);
      return api.importTrace(id, batch, draft.preview.review);
    },
    onSuccess: async summary => {
      await client.invalidateQueries({ queryKey: key(id) });
      setDraft(undefined);
      inspect.reset();
      select(summary.id);
      setDialog(undefined);
    },
    onError: e => {
      // A failed response can mean either a stale review or an accepted write
      // whose response was lost. Only another preview can distinguish them.
      setRetrySelection(draft?.selection);
      setDraft(undefined);
      inspect.reset();
      setError(e.message);
      setDialog(undefined);
    },
  });
  const remove = useMutation({
    gcTime: 0,
    mutationFn: (summary: Summary) => api.deleteTrace(id, index.project, summary),
    onSuccess: async () => {
      setDialog(undefined);
      select();
      client.removeQueries({ queryKey: [...key(id), index.project, selectedId] });
      await client.invalidateQueries({ queryKey: key(id) });
    },
    onError: async e => {
      setDeleting(undefined);
      setDialog(undefined);
      setError(e.message);
      await client.invalidateQueries({ queryKey: key(id) });
    },
  });
  const busy = inspect.isPending || save.isPending || remove.isPending;
  const close = () => { setError(undefined); setDialog(undefined); };
  const preview = (selection: Selection) => { setError(undefined); inspect.mutate(selection); };
  const back = () => {
    close();
    setRetrySelection(undefined);
    setDraft(undefined);
    inspect.reset();
    select();
    refresh();
  };
  const chosen = draft?.preview;
  const current = chosen?.report ?? detail.data?.report;
  const saved = detail.data?.summary;
  return (
    <section aria-label="Workflow traces" className="space-y-4 min-w-0">
      {!draft && !selectedId && !retrySelection ? (
        <TraceList index={index} select={select} busy={busy} upload={() => { close(); setDialog("file"); }}
          example={() => preview({ file: null, days: 7 })} />
      ) : (
        <div className="flex gap-3 items-center flex-wrap">
          <Button size="sm" variant="secondary" disabled={busy} onClick={back}><ArrowLeft size={14} /> All traces</Button>
          {chosen ? <>
            <h2 className="font-semibold text-sm">{draft?.selection.file ? "File preview" : "Example preview"}</h2>
            {chosen.change === "replay" ? <p className="text-xs text-ink-muted">Already saved. No changes.</p>
              : <p className="text-xs text-ink-muted">{plural(chosen.addedSpans, "new span")} · {chosen.updatedSpans} updated · {plural(chosen.addedLinks, "new link")} · {plural(chosen.addedFindings, "new finding")}</p>}
            {chosen.change === "replay"
              ? <Button className="ml-auto" size="sm" onClick={() => { setDraft(undefined); inspect.reset(); select(chosen.report.graph.id); }}>Open saved trace</Button>
              : <Button className="ml-auto" size="sm" disabled={busy} onClick={() => setDialog("save")}>{chosen.change === "extend" ? "Save evidence" : "Save trace"}</Button>}
          </> : saved && !detail.isError && <>
            <h2 className="font-semibold text-sm">Trace {short(saved.id)}</h2>
            <span className="text-xs text-ink-muted">Saved {timeText(saved.updatedAt)} · Expires {timeText(saved.expiresAt)}</span>
            <Button className="ml-auto" size="sm" variant="ghost" disabled={busy} onClick={() => { setError(undefined); setDeleting(saved); setDialog("delete"); }}>
              <Trash2 size={14} />Delete trace
            </Button>
          </>}
        </div>
      )}

      {error && !dialog && <p role="alert" className="text-danger text-sm">{error}</p>}
      {retrySelection && <Card className="space-y-3">
        <h2 className="font-semibold text-sm">Check the latest trace before saving</h2>
        <p className="text-sm text-ink-muted">The save could not be confirmed. Preview the {retrySelection.file ? "selected file" : "example"} again to compare it with local evidence. This will not retry the save.</p>
        <Button size="sm" variant="secondary" disabled={busy} onClick={() => preview(retrySelection)}>
          <RefreshCw size={14} />Review again
        </Button>
      </Card>}
      {inspect.isPending && !dialog && <p role="status" className="text-sm text-ink-muted">
        {retrySelection ? "Checking latest evidence…" : "Inspecting example…"}
      </p>}
      {selectedId && !draft && (!record || detail.isError)
        ? <Card className="flex items-center flex-wrap gap-3">
          <p role="alert" className="text-sm">Trace unavailable. It may have expired or been deleted.</p>
          <Button variant="secondary" size="sm" onClick={() => { refresh(); if (record) detail.refetch(); }}>
            <RefreshCw size={14} />Retry
          </Button>
        </Card>
        : current ? <TraceViewer key={chosen?.review ?? saved?.revision} report={current} />
        : selectedId && <p role="status" className="text-sm text-ink-muted">Reading trace…</p>}
      {dialog === "file" && <ImportTrace busy={busy} error={error} onClose={close} onPreview={preview} />}
      {dialog === "save" && chosen && <ConfirmDialog open onOpenChange={open => { if (!open && !busy) close(); }}
        title="Save reviewed evidence?" confirmLabel="Save locally" confirmVariant="primary" loading={busy}
        description={"Keep the displayed trace metadata, including scoped relationships, measurements and security observations. " +
          (chosen.expiresAt ? "The existing trace still expires " + timeText(chosen.expiresAt) + "." :
            "It expires after " + plural(chosen.keepDays, "day") + ".") + " Cleanup runs when you access traces. The original file stays separate."}
        onConfirm={() => { setError(undefined); save.mutate(); }} />}
      {dialog === "delete" && deleting && <ConfirmDialog open onOpenChange={open => { if (!open && !busy) close(); }}
        title="Delete this trace?" confirmLabel="Delete permanently" loading={busy}
        description={"Remove trace " + short(deleting.id) + " and its " + plural(deleting.spans, "span") +
          " from this project. Exported reports and original files stay in place. Recovery requires reimporting the source."}
        onConfirm={() => { setError(undefined); remove.mutate(deleting); }} />}
    </section>
  );
}

export default function ProjectTraces({ id }: { id: string }) {
  const index = useQuery({
    queryKey: key(id), queryFn: () => api.traces(id), retry: false, staleTime: 0,
    refetchInterval: 60_000,
  });
  if (index.isError) return <Card className="text-sm space-y-3">
    <p role="alert">Workflow traces unavailable. Check the project and local reader.</p>
    <Button size="sm" variant="secondary" onClick={() => index.refetch()}>Retry traces</Button>
  </Card>;
  if (!index.data) return <p role="status" className="text-sm text-ink-muted">Checking saved traces…</p>;
  return <Workspace key={index.data.project} id={id} index={index.data} refresh={() => index.refetch()} />;
}
