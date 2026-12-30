import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Boxes, ChevronRight, Download, FileUp, Plus, RefreshCw } from "lucide-react";
import { timeText } from "@/lib/activity";
import { api } from "@/lib/api";
import type { Detail, Library, Result, Version } from "@/lib/profiles";
import { ChangeResult } from "@/components/projects/ChangeReview";
import { ProfileAction, type ActionProps } from "@/components/profiles/ProfileAction";
import { ProfileEditor } from "@/components/profiles/ProfileEditor";
import { ProfileHistory } from "@/components/profiles/ProfileHistory";
import { Document, Entry, OriginLabel, short } from "@/components/profiles/ProfileParts";
import { ProfileSync } from "@/components/profiles/ProfileSync";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

function download(detail: Detail) {
  const url = URL.createObjectURL(new Blob([detail.document], { type: "application/json" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = detail.manifest.name.replaceAll(" ", "-").toLowerCase() + "-" + short(detail.version.revision) + ".json";
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function LibraryView({ data, select, edit, refresh }: {
  data: Library; select: (version: Version) => void; edit: (importing: boolean) => void; refresh: () => void;
}) {
  const { profiles, catalog } = data;
  return <section className="space-y-5">
    <div className="flex flex-wrap justify-between gap-4">
      <div className="space-y-1">
        <h2 className="font-semibold">Profile library</h2>
        <p className="max-w-xl text-sm text-ink-muted">Reuse settings and resource references across projects. Each assignment keeps its own targets and local decisions.</p>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button variant="secondary" onClick={() => edit(true)}><FileUp size={15} />Import profile</Button>
        <Button onClick={() => edit(false)}><Plus size={15} />New profile</Button>
      </div>
    </div>
    {profiles.length ? <Card className="divide-y divide-line p-0">
      {profiles.map(p => <button type="button" key={p.version.profile} onClick={() => select(p.version)}
        className="w-full text-left flex gap-3 items-center cursor-pointer p-4 hover:bg-raised/40">
        <Boxes size={19} className="shrink-0 text-accent" />
        <span className="flex-1 min-w-0 space-y-1">
          <span className="block font-medium text-sm [overflow-wrap:anywhere]">{p.name}</span>
          <span className="block text-xs text-ink-muted">v{p.number} · {p.items} entries · {timeText(p.savedAt)}</span>
          <span className="block text-xs text-ink-muted">{p.origin ? p.origin.kind + " · " + p.origin.collection : "Local"}
            {p.assigned && " · Assigned here · " + short(p.assigned)}</span>
        </span>
        <ChevronRight aria-hidden size={16} />
      </button>)}
    </Card> : <Card className="space-y-2 py-10 flex flex-col items-center text-center">
      <Boxes className="text-accent mb-2" size={28} />
      <h3 className="font-medium">No profiles yet</h3>
      <p className="max-w-sm text-sm text-ink-muted">Start with a blank profile or import a reviewed manifest. Saving a profile leaves project files untouched.</p>
    </Card>}
    <div className="flex flex-wrap items-center gap-3 text-xs text-ink-muted">
      <span>{catalog.candidates.length} local references · {catalog.gaps} scan gaps · {timeText(catalog.observedAt)}</span>
      <Button size="sm" variant="ghost" onClick={refresh}><RefreshCw size={13} />Refresh library</Button>
    </div>
  </section>;
}

function Header({ id, done, detail, select, edit }: ActionProps & {
  detail: Detail; select: (version: Version) => void; edit: (importing: boolean) => void;
}) {
  const { manifest, version, history, assignment } = detail;
  const current = history.find(row => row.version.revision === version.revision)!;
  const latest = current.number === history[0].number;
  return <div className="space-y-4 [overflow-wrap:anywhere]">
    <div className="flex flex-wrap justify-between gap-3">
      <div className="space-y-1">
        <div className="flex items-center gap-2 flex-wrap">
          <h2 className="text-lg font-semibold">{manifest.name}</h2><Badge>v{current.number}</Badge>
          <OriginLabel origin={manifest.origin} />
        </div>
        <p className="text-xs text-ink-muted">Saved {timeText(current.savedAt)} · {short(version.revision)}</p>
      </div>
      <div className="flex gap-2 items-center flex-wrap">
        {latest ? <>
          <Button size="sm" variant="secondary" onClick={() => edit(false)}>Edit profile</Button>
          <Button size="sm" variant="secondary" onClick={() => edit(true)}>Import update</Button>
        </> : <Button size="sm" variant="secondary" onClick={() => select(history[0].version)}>View latest</Button>}
        <Button size="sm" variant="secondary" onClick={() => download(detail)}><Download size={14} />Export JSON</Button>
        {latest && !assignment && <ProfileAction id={id} done={done} operation={{ action: "delete", version }}
          variant="danger" label="Delete" title={"Delete " + manifest.name + "?"} confirm="Delete all versions"
          description="Remove every version and all profile history from this computer. You must first detach this profile in all projects. Project files and recovery copies stay in place." />}
      </div>
    </div>
    <Card className="space-y-2 text-sm">
      {assignment ? <div className="space-y-2">
        <p>Assigned here · <code>{short(assignment.selection.version.revision)}</code> · {assignment.selection.targets.join(", ")}</p>
        {assignment.selection.version.revision !== version.revision && <>
          <p className="text-xs text-ink-muted">Viewing a different version. Assigning it will replace your saved decisions. Review any exceptions again.</p>
          <Button variant="secondary" size="sm" onClick={() => select(assignment.selection.version)}>View assigned version</Button>
        </>}
      </div> : <p className="text-ink-muted">Unassigned in this project</p>}
      <details>
        <summary className="cursor-pointer text-accent">Review {manifest.items.length} entries and export</summary>
        <ul className="divide-y divide-line">
          {manifest.items.map(item => <li key={item.slot} className="py-2 space-y-1">
            <p className="font-medium">{item.slot}</p><Entry item={item} />
          </li>)}
        </ul>
        <p className="text-xs text-ink-muted my-2">Check labels and identifying hashes before sharing. Local paths, assignments and file contents stay on this machine.</p>
        <Document document={detail.document} />
      </details>
    </Card>
  </div>;
}

function Notice({ result }: { result: Result | "saved" }) {
  const text = result === "saved" ? "Version saved. Assignments are unchanged." :
    "deleted" in result ? "Profile deleted." : "detached" in result ? "Profile detached. Project files are unchanged." :
    "action" in result ? "Check recorded." : result.files ? null : "Assignment updated. Project files are unchanged.";
  return <Card role="status" className="text-sm border-accent/30">
    {text || (typeof result !== "string" && "files" in result && result.files && <ChangeResult record={result.files} />)}
  </Card>;
}

export default function ProjectProfiles({ id, runtimes }: { id: string; runtimes: string[] }) {
  const cache = useQueryClient();
  const [version, view] = useState<Version>();
  const [compare, setCompare] = useState<string>();
  const [editing, editor] = useState<boolean>();
  const [result, notify] = useState<Result | "saved">();
  const key = ["agentbase", id, "profiles"];
  const library = useQuery({ queryKey: key, queryFn: () => api.profiles(id), retry: false, refetchOnWindowFocus: false });
  const selected = useQuery({
    queryKey: [...key, "version", version, compare], queryFn: () => api.profile(id, version!, compare),
    enabled: !!version, retry: false, refetchOnWindowFocus: false,
    placeholderData: prior => version && prior?.version.profile === version.profile && prior.version.revision === version.revision
      ? { ...prior, comparison: null, compared: null } : undefined,
  });
  const detail = selected.data;
  function top() {
    document.querySelector("nav[aria-label='Project views']")?.scrollIntoView({ block: "start" });
  }
  function select(next?: Version, notice?: Result | "saved") {
    editor(undefined);
    setCompare(undefined);
    view(next);
    notify(notice);
    top();
  }
  function done(change: Result) {
    if ("deleted" in change) select(undefined, change);
    else { notify(change); top(); }
    void cache.invalidateQueries({ queryKey: ["agentbase", id] });
  }
  const refresh = () => { void library.refetch(); };
  function edit(importing: boolean) {
    notify(undefined); editor(importing); top();
  }
  if (library.error || (version && selected.error)) return <Card className="text-sm space-y-3">
    <p role="alert">{(library.error ?? selected.error)?.message || "Profile library unavailable."}</p>
    <div className="flex flex-wrap gap-2">
      <Button size="sm" variant="secondary" onClick={() => { refresh(); if (version) void selected.refetch(); }}>Retry profiles</Button>
      {version && <Button size="sm" variant="ghost" onClick={() => select()}>All profiles</Button>}
    </div>
  </Card>;
  if (!library.data || (version && !detail)) return <p role="status" className="text-sm text-ink-muted">Checking profiles…</p>;
  const { catalog } = library.data;
  if (editing !== undefined) return <ProfileEditor id={id} catalog={catalog} base={detail} importing={editing}
    close={() => select(version)} saved={next => { select(next, "saved"); void cache.invalidateQueries({ queryKey: key }); }} />;
  return <div className="space-y-5">
    {result && <Notice result={result} />}
    {detail ? <>
      <Button variant="ghost" size="sm" onClick={() => select()}><ArrowLeft size={14} />All profiles</Button>
      <Header id={id} done={done} detail={detail} select={select} edit={edit} />
      <ProfileSync key={detail.version.revision + (detail.assignment?.stamp ?? "")} id={id}
        detail={detail} catalog={catalog} runtimes={runtimes} refresh={refresh} done={done} />
      <div className="border-t border-line pt-5">
        <ProfileHistory id={id} done={done} detail={detail} select={select} compare={compare} setCompare={setCompare} />
      </div>
    </> : <LibraryView data={library.data} select={select} edit={edit} refresh={refresh} />}
  </div>;
}
