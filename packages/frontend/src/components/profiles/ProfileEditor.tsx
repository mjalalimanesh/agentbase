import { useRef, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { ArrowLeft, FileUp } from "lucide-react";
import { api } from "@/lib/api";
import type { Catalog, Detail, Draft, Manifest, Origin, Version } from "@/lib/profiles";
import { fieldStyle } from "@/components/projects/SettingEditor";
import { EntryEditor } from "@/components/profiles/EntryEditor";
import { Differences, Document, OriginLabel, ProfileDialog } from "@/components/profiles/ProfileParts";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

interface Props {
  id: string; catalog: Catalog; base?: Detail; importing: boolean; close: () => void; saved: (version: Version) => void;
}

function nextVersion(base?: Detail): Manifest {
  if (!base) return { schema: 1, name: "", origin: null, items: [] };
  const { manifest, version } = base;
  return { ...manifest, origin: manifest.origin && {
    ...manifest.origin, release: manifest.origin.release + 1, previous: version.revision,
  } };
}

function Fields({ base, manifest, catalog, set }: {
  base?: Detail; manifest: Manifest; catalog: Catalog; set: (m: Manifest) => void;
}) {
  const { origin, name, items } = manifest;
  return <div className="space-y-5">
    <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3 text-sm">
      <label>Profile name
        <Input className="mt-1.5" maxLength={48} placeholder="Local tools" value={name} onChange={e => set({ ...manifest, name: e.target.value })} />
      </label>
      {!base && <label>Collection type
        <select className={fieldStyle} value={origin?.kind ?? ""} onChange={e => set({
          ...manifest, origin: e.target.value ? {
            kind: e.target.value as Origin["kind"], collection: origin?.collection ?? "", release: 1, previous: null,
          } : null,
        })}>
          <option value="">Local</option><option value="team">Team</option><option value="community">Community</option>
        </select>
      </label>}
      {origin && (base ? <div className="self-center"><OriginLabel origin={origin} /></div> :
        <label>Collection name
          <Input className="mt-1.5" maxLength={48} value={origin.collection}
            onChange={e => set({ ...manifest, origin: { ...origin, collection: e.target.value } })} />
        </label>)}
    </div>
    <p className="text-xs text-ink-muted">Names and entry IDs appear in exports. Use short public labels with letters, digits, spaces and hyphens.</p>
    <EntryEditor catalog={catalog} items={items} set={next => set({ ...manifest, items: next })} />
  </div>;
}

function FileInput({ document, set }: { document: string; set: (document: string) => void }) {
  const file = useRef<HTMLInputElement>(null);
  const [message, report] = useState("");
  const change = useRef(0);
  return <div className="space-y-3 text-sm">
    <p>Use a schema 1 JSON file up to 64 KiB. Remove secrets and private data before loading it. The local worker validates your file for review.</p>
    <input hidden type="file" accept=".json,application/json" ref={file} aria-label="Profile file" onChange={async e => {
      const source = e.target.files?.[0];
      if (!source) return;
      e.target.value = "";
      const revision = ++change.current;
      set("");
      if (source.size > 65536) return report("File exceeds 64 KiB.");
      report("");
      try {
        const text = new TextDecoder("utf-8", { fatal: true }).decode(await source.arrayBuffer());
        if (revision === change.current) set(text);
      } catch {
        if (revision === change.current) report("Could not read this file as UTF-8.");
      }
    }} />
    <Button variant="secondary" onClick={() => file.current?.click()}><FileUp size={15} />Choose JSON file</Button>
    <label className="block">Manifest JSON
      <textarea className={fieldStyle + " font-mono text-xs"} rows={12} spellCheck={false} value={document} maxLength={65536}
        onChange={e => { change.current++; set(e.target.value); report(""); }} />
    </label>
    {message && <p role="alert" className="text-warning">{message}</p>}
  </div>;
}

export function ProfileEditor({ id, base, importing, close, saved, catalog }: Props) {
  const [manifest, set] = useState(() => nextVersion(base));
  const [document, update] = useState("");
  const review = useMutation({ mutationFn: (draft: Draft) => api.reviewProfile(id, draft), gcTime: 0 });
  const save = useMutation({
    mutationFn: () => api.saveProfile(id, review.variables!, review.data!.token),
    onSuccess: result => saved(result.version),
  });
  const plan = review.data;
  const reset = () => { review.reset(); save.reset(); };
  const label = importing ? (base ? "Import update" : "Import profile") : (base ? "Edit profile" : "New profile");
  return <section className="space-y-5 [overflow-wrap:anywhere]">
    <div className="space-y-3">
      <Button size="sm" variant="ghost" onClick={close}><ArrowLeft size={14} />Cancel</Button>
      <h2 className="text-lg font-semibold">{label}{base && " · " + base.manifest.name}</h2>
      {base && <p className="text-xs text-ink-muted">Current revision · <code>{base.version.revision}</code></p>}
    </div>
    <fieldset className="space-y-4 min-w-0" disabled={review.isPending}>
      {importing ? <FileInput document={document} set={update} /> :
        <Fields manifest={manifest} catalog={catalog} base={base} set={set} />}
      {review.error && <p role="alert" className="text-sm text-warning">{review.error.message}</p>}
      <Button disabled={importing ? !document.trim() : !manifest.name.trim()}
        onClick={() => review.mutate({ document: importing ? document : JSON.stringify(manifest), base: base?.version ?? null })}>
        {review.isPending ? "Checking…" : "Review version"}
      </Button>
    </fieldset>
    {plan && <ProfileDialog title={"Review " + plan.manifest.name} description="This saves a version in your local library. Project files and assignments stay unchanged."
      close={reset} pending={save.isPending}>
      <div className="space-y-2 text-sm">
        <OriginLabel origin={plan.manifest.origin} />
        {plan.previousName && plan.previousName !== plan.manifest.name && <p>Name · {plan.previousName} → {plan.manifest.name}</p>}
        {plan.manifest.origin?.previous && <p className="text-xs">Previous · <code>{plan.manifest.origin.previous}</code></p>}
        <p className="text-xs">New revision · <code>{plan.revision}</code></p>
        {(importing || plan.manifest.origin) && <p className="border-l-2 border-warning pl-3">
          Publisher identity is unverified. Check the source and revision independently. Executable resources need a separate local review.
        </p>}
      </div>
      <Document document={plan.document} />
      <Differences rows={plan.differences} />
      {save.error && <p role="alert" className="text-sm text-warning">{save.error.message}</p>}
      <div className="flex flex-wrap gap-2 justify-end">
        <Button disabled={save.isPending} variant="secondary" onClick={reset}>Back</Button>
        <Button disabled={save.isPending || save.isError} onClick={() => save.mutate()}>Save version</Button>
      </div>
    </ProfileDialog>}
  </section>;
}
