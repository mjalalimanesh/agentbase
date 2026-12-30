import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Loader2, Plus, RotateCcw, Trash2 } from "lucide-react";
import { api, type DirectoryChange, type DirectoryList, type DirectoryPreview } from "@/lib/api";
import { Card } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { FolderPickerDialog, canUseNativePicker } from "@/components/ui/folder-picker-dialog";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { useToastStore } from "@/components/ui/toaster";

const key = ["project-directories"];
type Review = { change: DirectoryChange; preview: DirectoryPreview };

function Changes({ preview }: { preview: DirectoryPreview }) {
  return <div className="space-y-3 text-sm leading-relaxed">
    {preview.forget ? <p>Remove the previous directory list from local recovery. Current project access stays the same.</p> : <>
      {preview.added.length > 0 && <section className="space-y-1">
        <h3 className="font-medium">Grant access</h3>
        {preview.added.map(path => <code key={path} className="block bg-raised rounded px-2 py-1 text-xs [overflow-wrap:anywhere]">{path}</code>)}
        <p className="text-ink-muted">This includes current and future projects one level below each folder. Existing history and collection settings for those paths become available again.</p>
      </section>}
      {preview.removed.length > 0 && <section className="space-y-1">
        <h3 className="font-medium">Revoke access</h3>
        {preview.removed.map(path => <code key={path} className="block bg-raised rounded px-2 py-1 text-xs [overflow-wrap:anywhere]">{path}</code>)}
        <p className="text-ink-muted">Connected readers stop. Stored evidence and project files remain on disk. Disable collection or delete history in the project first if needed.</p>
      </section>}
      {!preview.added.length && !preview.removed.length && <p>Change discovery order. The first 200 eligible projects are shown.</p>}
      <p className="text-ink-muted">One previous list is kept locally for recovery. You can forget it in Settings.</p>
    </>}
  </div>;
}

function Editor({ state, reload }: { state: DirectoryList; reload: () => void }) {
  const client = useQueryClient();
  const toast = useToastStore(s => s.addToast);
  const [draft, setDraft] = useState(state.roots);
  const [browse, setBrowse] = useState<number>();
  const [picking, setPicking] = useState<number>();
  const [review, setReview] = useState<Review>();
  const [message, setMessage] = useState<string>();
  const preview = useMutation({
    gcTime: 0,
    mutationFn: async (change: DirectoryChange) => ({ change, preview: await api.previewDirectories(state.revision, change) }),
    onSuccess: result => setReview(result),
    onError: e => setMessage(e.message),
  });
  const save = useMutation({
    gcTime: 0,
    mutationFn: ({ change, preview }: Review) => api.applyDirectories(state.revision, change, preview.review),
    onSuccess: async data => {
      setReview(undefined);
      client.setQueryData(key, data);
      await client.invalidateQueries({ predicate: q => q.queryKey[0] !== key[0] });
      toast({ type: "success", title: "Directory settings saved" });
    },
    onError: e => { setReview(undefined); setMessage(e.message); },
  });
  const busy = preview.isPending || save.isPending || picking !== undefined;
  const dirty = state.roots.length !== draft.length || draft.some((p, i) => p !== state.roots[i]);
  const update = (paths: string[]) => { setDraft(paths); setMessage(undefined); };
  const edit = (i: number, path: string) => update(draft.map((p,j) => i === j ? path : p));
  const pick = async (i: number) => {
    if (!canUseNativePicker()) { setBrowse(i); return; }
    setPicking(i);
    try { edit(i, (await api.pickFolder()).path); }
    catch (error) { if (!(error instanceof Error && error.message === "cancelled")) setBrowse(i); }
    finally { setPicking(undefined); }
  };
  const check = (change: DirectoryChange) => { setMessage(undefined); preview.mutate(change); };
  return <>
    <p className="text-sm leading-relaxed text-ink-muted">
      Add the folder <strong className="text-ink">containing</strong> your projects. AgentBase can inspect each immediate project and edit supported files there. Saving a directory does not enable session collection.
    </p>
    {draft.map((path,i) => <div key={i} className="space-y-1">
      <div className="flex gap-1 items-center">
        <Input className="flex-1 min-w-0 bg-surface" value={path} disabled={busy} placeholder="~/code or an absolute path"
          spellCheck={false} autoComplete="off" aria-label={"Project parent " + (i + 1)}
          onChange={e => edit(i,e.target.value)} />
        <Button variant="ghost" size="icon" disabled={busy} onClick={() => pick(i)} aria-label={"Browse for parent " + (i + 1)}>
          {picking === i ? <Loader2 size={16} className="animate-spin" /> : <FolderOpen size={16} />}
        </Button>
        <Button variant="ghost" size="icon" disabled={busy} onClick={() => update(draft.filter((_,j) => j !== i))}
          aria-label={"Remove parent " + (i + 1)}><Trash2 size={15} className="text-danger" /></Button>
      </div>
      {state.unavailable.includes(path) && <p role="alert" className="text-xs text-warning">Unavailable or replaced. Remove this entry and review the new folder separately.</p>}
    </div>)}
    {!draft.length && <p className="text-sm text-ink-muted">{dirty ? "The reviewed list will be empty." : "No project directories trusted."}</p>}
    <div className="flex gap-2 items-center flex-wrap">
      <Button size="sm" variant="secondary" disabled={busy || draft.length >= 64} onClick={() => update([...draft,""])}>
        <Plus size={14} />Add directory
      </Button>
      {dirty && <>
        <Button size="sm" disabled={busy || draft.some(s => !s.trim())} onClick={() => check({ type: "replace", roots: draft })}>Review changes</Button>
        <Button size="sm" variant="ghost" disabled={busy} onClick={() => update(state.roots)}>Discard</Button>
      </>}
    </div>
    {message && <div role="alert" className="text-sm text-danger space-y-2">
      <p>{message}</p>
      <Button variant="secondary" size="sm" onClick={() => { update(state.roots); reload(); }}>Reload directories</Button>
    </div>}
    {state.canRestore && !dirty && <div className="flex flex-wrap items-center gap-2 border-t border-line pt-3">
      <Button size="sm" variant="secondary" disabled={busy} onClick={() => check({type:"restore"})}>
        <RotateCcw size={14} />Review previous list
      </Button>
      <Button size="sm" variant="ghost" disabled={busy} onClick={() => check({type:"forget"})}>Forget previous list</Button>
    </div>}
    {review && <Dialog open onOpenChange={open => { if (!open && !busy) setReview(undefined); }}>
      <DialogContent className="w-[calc(100vw-2rem)] max-w-lg max-h-[90dvh] overflow-auto border-line bg-surface space-y-4">
        <DialogHeader className="pr-4">
          <DialogTitle>{review.preview.forget ? "Forget the previous list?" : "Review project access"}</DialogTitle>
          <DialogDescription>Changes affect this local AgentBase account and every open tab.</DialogDescription>
        </DialogHeader>
        <Changes preview={review.preview} />
        <DialogFooter className="gap-2 sm:gap-0">
          <Button variant="secondary" disabled={busy} onClick={() => setReview(undefined)}>Cancel</Button>
          <Button variant={review.preview.forget ? "danger" : "primary"} disabled={busy} onClick={() => save.mutate(review)}>
            {review.preview.forget ? "Forget list" : "Apply directory changes"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>}
    {browse !== undefined && <FolderPickerDialog open onOpenChange={open => { if (!open) setBrowse(undefined); }}
      initialPath={draft[browse]} onSelect={path => { edit(browse,path); setBrowse(undefined); }} />}
  </>;
}

export function ProjectDirectories() {
  const query = useQuery({
    queryKey:key, queryFn:api.directories, retry:false, gcTime:0, refetchOnWindowFocus:false,
  });
  return <Card role="region" aria-label="Project directories" className="max-w-2xl p-5 sm:p-6 space-y-4">
    <h2 className="font-semibold">Project directories</h2>
    {query.isError ? <div role="alert" className="space-y-2 text-sm">
      <p>{query.error.message}</p>
      <p className="text-ink-muted">Directory review requires the local Linux worker and a readable, owner-controlled directory list.</p>
      <Button size="sm" variant="secondary" onClick={() => query.refetch()}>Retry directories</Button>
    </div> : query.data ? <Editor key={query.data.revision} state={query.data} reload={() => query.refetch()} />
      : <p role="status" className="text-sm text-ink-muted">Checking directory access…</p>}
  </Card>;
}
