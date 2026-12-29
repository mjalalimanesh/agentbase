import { useState } from "react";
import { useParams } from "react-router-dom";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { PageHeader } from "@/components/layout/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { mcpTarget } from "@/components/mcp/mcpFormat";
import { Plus, Trash2, RefreshCw, ShieldCheck, Wrench, LogIn } from "lucide-react";
import type { McpServer, McpReview } from "@/lib/types";

interface KvRow {
  key: string;
  value: string;
}

function KeyValueEditor({
  rows,
  onChange,
  keyPlaceholder,
  valuePlaceholder,
}: {
  rows: KvRow[];
  onChange: (rows: KvRow[]) => void;
  keyPlaceholder?: string;
  valuePlaceholder?: string;
}) {
  const update = (i: number, patch: Partial<KvRow>) => {
    const next = rows.map((r, idx) => (idx === i ? { ...r, ...patch } : r));
    onChange(next);
  };
  const remove = (i: number) => onChange(rows.filter((_, idx) => idx !== i));
  const add = () => onChange([...rows, { key: "", value: "" }]);

  return (
    <div className="space-y-1.5">
      {rows.map((row, i) => (
        <div key={i} className="flex items-center gap-1.5">
          <Input
            value={row.key}
            onChange={(e) => update(i, { key: e.target.value })}
            placeholder={keyPlaceholder ?? "Name"}
            className="h-8 font-mono text-xs"
          />
          <Input
            type="password" autoComplete="new-password"
            value={row.value}
            onChange={(e) => update(i, { value: e.target.value })}
            placeholder={valuePlaceholder ?? "Value"}
            className="h-8 font-mono text-xs"
          />
          <Button
            size="sm"
            variant="ghost"
            className="h-8 px-2 shrink-0"
            aria-label="Remove entry"
            onClick={() => remove(i)}
          >
            <Trash2 size={13} />
          </Button>
        </div>
      ))}
      <Button size="sm" variant="secondary" onClick={add}>
        <Plus size={13} />
        Add
      </Button>
    </div>
  );
}

function rowsToMap(rows: KvRow[]): Record<string, string> | undefined {
  const map: Record<string, string> = {};
  for (const row of rows) {
    if (row.key.trim()) map[row.key.trim()] = row.value;
  }
  return Object.keys(map).length ? map : undefined;
}

function countText(n: number, label: string) {
  return n + " " + label + (n === 1 ? "" : "s");
}

function Credentials({ server }: { server: McpServer }) {
  const [headerRows, setHeaderRows] = useState<KvRow[]>([]);
  const [envRows, setEnvRows] = useState<KvRow[]>([]);
  const [change, setChange] = useState<"replace" | "clear">();
  const client = useQueryClient();
  const queryKey = ["mcp-auth", server.id];
  const saved = useQuery({ queryKey, queryFn: () => api.getMcpAuth(server.id) });
  const save = useMutation({
    mutationFn: async (operation: "replace" | "clear") => {
      if (operation === "clear") await api.clearMcpAuth(server.id);
      else await api.setMcpAuth(server.id, { headers: rowsToMap(headerRows), env: rowsToMap(envRows) });
    },
    onSuccess: () => {
      setHeaderRows([]);
      setEnvRows([]);
      client.invalidateQueries({ queryKey });
    },
    onSettled: () => setChange(undefined),
  });
  const rows = [...headerRows, ...envRows];
  const valid = rows.length && rows.every(r => r.key.trim() && r.value);
  const count = saved.data;
  return (
    <Card className="text-sm space-y-4">
      <h2 className="font-semibold flex items-center gap-2"><ShieldCheck size={16} />Local credentials</h2>
      <p className="text-xs text-ink-muted">{count
        ? countText(count.headerCount, "saved header") + " · " + countText(count.envCount, "saved environment value") + " · " + (count.oauthAuthorized ? "OAuth credentials saved" : "No saved OAuth credentials")
        : saved.isError ? "Could not read local credential counts." : "Checking local credentials…"}</p>
      <p className="text-xs text-ink-muted">Values stay hidden and expire on server restart. Changes apply to this exact declaration only. Changing the command or endpoint requires new credentials.</p>
      <details className="space-y-3">
        <summary className="cursor-pointer font-medium">Manage overrides</summary>
        <p className="text-xs text-ink-muted">New values replace all saved headers and environment overrides for this server. AgentBase holds credentials in memory until the local server stops.</p>
        {server.transport === "stdio"
          ? <KeyValueEditor rows={envRows} onChange={setEnvRows} keyPlaceholder="Environment variable" />
          : <KeyValueEditor rows={headerRows} onChange={setHeaderRows} keyPlaceholder="Header name" />}
        <div className="flex flex-wrap gap-2">
          <Button size="sm" disabled={!valid || save.isPending || !count} onClick={() => setChange("replace")}>Replace overrides</Button>
          <Button size="sm" variant="danger" disabled={!count || save.isPending} onClick={() => setChange("clear")}>Clear credentials</Button>
        </div>
      </details>
      {save.isError && <p role="alert" className="text-danger">Credentials could not be updated.</p>}
      {save.isSuccess && <p role="status" className="text-success">Saved credentials updated.</p>}
      <ConfirmDialog open={!!change} onOpenChange={open => { if (!open && !save.isPending) setChange(undefined); }}
        title={change === "clear" ? "Clear local credentials?" : "Replace saved overrides?"}
        description={change === "clear" ? "Remove saved overrides and OAuth credentials for this declaration. The server configuration is unchanged."
          : "All previous overrides for this declaration will be replaced. OAuth credentials are retained."}
        loading={save.isPending} onConfirm={() => change && save.mutate(change)} />
    </Card>
  );
}

function ReviewText({ review }: { review: McpReview }) {
  const { server } = review;
  const command = server.transport === "stdio";
  return (
    <span className="block space-y-3 [overflow-wrap:anywhere]">
      <span className="block font-mono text-ink">{server.name} · {mcpTarget(server)}</span>
      <span className="block">AgentBase will {review.action === "authorize"
        ? "contact this endpoint to start authorization. Tool discovery requires a separate confirmation."
        : command ? "run this command with your account permissions and request a tool list. It may read files, install packages or use the network."
          : "contact this endpoint to request a tool list. The server may receive configured headers or credentials."}</span>
      <span className="block">{countText(server.environment, "environment value")} · {countText(server.headers, "header")} · {countText(review.overrides, "stored override")}
        {review.oauth && " · OAuth credentials"}{server.customDirectory && " · custom working directory"}</span>
      <span className="block">Verify the full {command ? "command and arguments" : "URL"} in the source before proceeding. Only continue if you trust this server.</span>
      <code className="block text-xs">{server.sourceFile}</code>
    </span>
  );
}

function ServerPanel({ server }: { server: McpServer }) {
  const queryClient = useQueryClient();
  const [approval, setApproval] = useState<McpReview>();
  const [waitingSince, setWaitingSince] = useState<number>();
  const review = useMutation({
    mutationFn: (action: McpReview["action"]) => api.reviewMcp(server.id, action),
    onSuccess: setApproval,
    retry: false,
  });
  const tools = useMutation({ mutationFn: api.getMcpTools, retry: false });
  const authorize = useMutation({
    mutationFn: api.startMcpOAuth,
    retry: false,
    onSuccess: data => {
      if (data.authorizationUrl) {
        setWaitingSince(Date.now());
        window.open(data.authorizationUrl, "_blank", "noopener,noreferrer");
      }
      queryClient.invalidateQueries({ queryKey: ["mcp-auth", server.id] });
    },
  });
  const status = useQuery({
    queryKey: ["mcp-oauth", server.id, waitingSince],
    queryFn: async () => {
      if (Date.now() - (waitingSince ?? 0) > 120000) return "expired";
      if (!(await api.getMcpOAuthStatus(server.id)).authorized) return "waiting";
      await queryClient.invalidateQueries({ queryKey: ["mcp-auth", server.id] });
      return "authorized";
    },
    enabled: !!waitingSince,
    refetchInterval: q => ["authorized", "expired"].includes(q.state.data ?? "") ? false : 2000,
    refetchOnWindowFocus: false,
    staleTime: Infinity,
  });
  const pending = tools.isPending || review.isPending || authorize.isPending;
  const result = tools.data;
  const remote = ["http", "sse"].includes(server.transport);
  const available = server.enabled !== false && (remote ? !!server.origin : !!server.launcher);
  const label = (value: string) => <span className="text-xs text-ink-muted">{value}</span>;
  const failure = review.error ?? authorize.error ?? tools.error;
  const authDone = authorize.data?.authorized || status.data === "authorized";
  return (
    <div className="space-y-5">
      <PageHeader title={server.name} description={server.agentName + " · " + (server.projectName ?? "User configuration")}
        breadcrumbs={[{ label: "MCP Servers", href: "/mcp" }, { label: server.name }]} />
      <Card className="space-y-3 text-sm [overflow-wrap:anywhere]">
        <div className="flex items-center flex-wrap gap-2">
          <h2 className="font-semibold">Configured server</h2>
          <Badge>{server.transport}</Badge>
          {server.enabled === false && <Badge variant="warning">Disabled</Badge>}
        </div>
        <div>{label(remote ? "Origin" : "Executable")}<p className="font-mono">{mcpTarget(server)}</p></div>
        <div>{label("Source")}<p className="font-mono">{server.sourceFile}</p></div>
        <p className="text-xs text-ink-muted">Configured environment values · {server.environment} Headers · {server.headers}
          {server.customDirectory && " Custom working directory"}</p>
        {server.tools && <p>Tool filters · {server.tools.enabled.length} enabled · {server.tools.disabled.length} disabled</p>}
      </Card>

      <Card className="space-y-4 text-sm">
        <div className="flex items-center justify-between flex-wrap gap-3">
          <h2 className="font-semibold flex items-center gap-2"><Wrench size={15} />Live discovery</h2>
          <div className="flex flex-wrap gap-2">
            {remote && <Button variant="secondary" size="sm" disabled={pending || !available}
              onClick={() => review.mutate("authorize")}><LogIn size={14} />Authorize</Button>}
            <Button variant="secondary" size="sm" disabled={pending || !available}
              onClick={() => review.mutate("tools")}><RefreshCw size={14} />{result ? "Refresh tools" : "Fetch tools"}</Button>
          </div>
        </div>
        <p className="text-xs text-ink-muted">{available
          ? "AgentBase asks before each live action. Tool descriptions come from the server. No tools are invoked."
          : "Live checks are unavailable for this declaration."}</p>
        {pending && <p role="status">{review.isPending ? "Preparing local review…" : "Contacting server…"}</p>}
        {failure && <p role="alert" className="text-danger">{failure.message}</p>}
        {authorize.data?.error && <p role="alert" className="text-danger">{authorize.data.error}</p>}
        {authDone && <p role="status">Authorization complete. Fetch tools when ready.</p>}
        {status.data === "expired" && <p role="alert">Authorization timed out. Review the server again.</p>}
        {authorize.data?.authorizationUrl && !authDone && status.data !== "expired" && (
          <a className="text-accent underline" href={authorize.data.authorizationUrl} rel="noreferrer" target="_blank">Continue authorization in a new tab</a>
        )}
        {result && (
          <div className="space-y-2">
            <p className="text-xs text-ink-muted">Requested by AgentBase · {new Date(result.finishedAt).toLocaleTimeString()}</p>
            {result.error ? <p role="alert" className="text-danger">{result.error}</p>
              : result.authRequired ? <p>Authorization required.</p>
              : result.tools.length === 0 ? <p>No tools returned.</p>
              : result.tools.map((tool, index) => (
                <div key={index} className="rounded-md bg-raised px-3 py-2 [overflow-wrap:anywhere]">
                  <code className="text-xs">{tool.name}</code>
                  {tool.description && <p className="text-xs text-ink-muted mt-1">{tool.description}</p>}
                </div>
              ))}
          </div>
        )}
      </Card>
      <Credentials server={server} />
      <ConfirmDialog open={!!approval} onOpenChange={open => { if (!open) setApproval(undefined); }}
        title={approval?.action === "authorize" ? "Start authorization?" : remote ? "Contact this MCP server?" : "Run this MCP server?"}
        description={approval && <ReviewText review={approval} />}
        confirmLabel={approval?.action === "authorize" ? "Start authorization" : "Fetch tools"}
        onConfirm={() => {
          if (!approval) return;
          setApproval(undefined);
          if (approval.action === "authorize") {
            setWaitingSince(undefined);
            authorize.mutate(approval);
          } else tools.mutate(approval);
        }} />
    </div>
  );
}

export default function McpDetailPage() {
  const { serverId } = useParams<{ serverId: string }>();
  const query = useQuery({ queryKey: ["mcp"], queryFn: () => api.getMcpServers() });
  if (query.isLoading) return <p role="status">Reading local declarations…</p>;
  const server = query.data?.servers.find(s => s.id === serverId);
  if (query.isError || !server) return (
    <div className="space-y-3">
      <PageHeader title="MCP declaration unavailable" breadcrumbs={[{ label: "MCP Servers", href: "/mcp" }]} />
      <p className="text-sm text-ink-muted">The configuration may have changed. Return to MCP Servers and select a current declaration.</p>
    </div>
  );
  return <ServerPanel key={server.id} server={server} />;
}
