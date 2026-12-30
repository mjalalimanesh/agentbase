import { ArrowRight, ShieldAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import type { Severity, Transfer } from "@/lib/traces";
import { Citation, Citations, capabilities, human, plural, short, type Navigation } from "@/components/traces/display";
import { RelationshipRow } from "@/components/traces/Evidence";

const risks: Record<string, string> = {
  unexpectedExpansion: "The recipient gained access beyond the expected set.",
  expansionUsed: "The recipient reported using an unexpected grant.",
  useOutsideGrant: "Reported use includes a capability absent from the reported grant.",
  sensitiveCombination: "Network access and access to secrets were both reported.",
  unreviewedDelegation: "The grant expanded into sensitive capabilities without a stated expectation.",
};

function Priority({ severity }: { severity: Severity }) {
  return <Badge variant={severity === "high" ? "danger" : severity === "medium" ? "warning" : "default"}>
    {human(severity)} priority
  </Badge>;
}

function Review({ transfer: t, nav }: { transfer: Transfer; nav: Navigation }) {
  const { spans, relationships } = nav.report.graph;
  const parent = spans.find(s => s.id === t.parent)!;
  const child = spans.find(s => s.id === t.child)!;
  const edge = relationships.find(r => r.link.id === t.link)!;
  const rows: [string, string[] | null][] = [
    ["Sender grants", parent.grants], ["Sender use", parent.used],
    ["Recipient grants", child.grants], ["Recipient use", child.used],
    ["Expected", edge.link.expectedGrants], ["Added", t.expanded],
    ["Unexpected", t.unexpected], ["Added and used", t.exercised],
  ];
  return (
    <Card className="space-y-3" id={"transfer-" + t.link}>
      <div className="flex gap-2 items-center flex-wrap text-sm">
        <h4 className="font-semibold">{human(edge.link.kind)}</h4>
        <span className="text-xs font-mono text-ink-muted">{short(t.link)}</span>
        {t.severity && <Priority severity={t.severity} />}
      </div>
      <div className="flex items-center flex-wrap gap-2 text-sm">
        <Citation nav={nav} id={t.parent} /><ArrowRight size={14} /><Citation nav={nav} id={t.child} />
      </div>
      {t.risks.length ? <ul className="border-l-2 border-warning pl-3 space-y-1 text-sm">
        {t.risks.map(r => <li key={r}>{risks[r] ?? human(r)}</li>)}
      </ul> : <p className="text-sm text-ink-muted">No matching risk pattern in this evidence.</p>}
      <dl className="grid grid-cols-2 gap-3 text-xs">
        {rows.map(([name, set]) => <div key={name} className="space-y-1">
          <dt className="text-ink-muted">{name}</dt><dd className="leading-relaxed">{capabilities(set)}</dd>
        </div>)}
      </dl>
      {!!t.outsideGrant?.length && <p className="text-sm">Use outside grant · {capabilities(t.outsideGrant)}</p>}
    </Card>
  );
}

export function TraceSecurity({ nav }: { nav: Navigation }) {
  const { graph, security } = nav.report;
  const transfers = [...security.transfers].sort((a,b) => Number(!!b.severity) - Number(!!a.severity));
  return <section aria-label="Security review" className="grid lg:grid-cols-2 gap-5 items-start">
    <div className="space-y-3">
      <h3 className="text-sm font-semibold">Incidents to review · {security.incidents.length}</h3>
      {!security.incidents.length && <Card className="text-sm text-ink-muted">No linked findings in the submitted spans. Missing evidence can conceal risks.</Card>}
      {security.incidents.map(i => <Card key={i.id} className="space-y-3 text-sm">
        <div className="flex items-center flex-wrap gap-2"><ShieldAlert size={16} />
          <h4 className="font-medium">Incident {short(i.id)}</h4>
          <Priority severity={i.severity} />
        </div>
        <div className="space-y-1">
          <p className="text-ink-muted text-xs">Affected steps</p>
          <Citations nav={nav} ids={i.anchors} />
        </div>
        {i.transfers.map(link => <a key={link} className="block text-sm underline underline-offset-4" href={"#transfer-" + link}>
          Review transfer {short(link)}</a>)}
        {graph.findings.filter(f => i.findings.includes(f.id)).map(f =>
          <div key={f.id} className="border-l-2 border-line-strong pl-3 space-y-1.5">
            <p className="text-xs text-ink-muted">External source {short(f.source)} · {short(f.id)}</p>
            <p>{human(f.signal)} · {f.severity} · <Citation nav={nav} id={f.span} /></p>
          </div>)}
        <div className="space-y-2">
          <p className="text-ink-muted text-xs">Downstream work to check</p>
          <Citations nav={nav} ids={i.downstream} />
          {i.partial && <p className="text-xs text-ink-muted">Incomplete trace. Additional work may be outside the observed path.</p>}
        </div>
        {i.paths.length > 0 && <details>
          <summary className="cursor-pointer text-xs font-medium">Follow {plural(i.paths.length, "recorded link")}</summary>
          {graph.relationships.filter(r => i.paths.includes(r.link.id)).map(r => <RelationshipRow key={r.link.id} nav={nav} edge={r} />)}
        </details>}
      </Card>)}
      {!!security.unresolvedFindings.length && <Card className="space-y-2 text-sm">
        <h4 className="font-semibold">Unlinked findings</h4>
        {graph.findings.filter(f => security.unresolvedFindings.includes(f.id)).map(f =>
          <p key={f.id}>{human(f.signal)} · {f.severity} · Missing step {short(f.span)}</p>)}
      </Card>}
      <p className="text-xs leading-relaxed text-ink-muted">Confirm these claims against the original source. Check whether the grants were intended and what the linked steps actually did. A downstream link alone cannot establish impact.</p>
    </div>
    <div className="space-y-3">
      <h3 className="text-sm font-semibold">Handoffs and delegations · {transfers.length}</h3>
      {transfers.map(t => <Review key={t.link} transfer={t} nav={nav} />)}
      {!transfers.length && <Card className="text-sm text-ink-muted">No recorded transfers with both endpoints. Inferred and unresolved links are excluded.</Card>}
    </div>
  </section>;
}
