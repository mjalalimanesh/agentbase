import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ChevronDown, Radio, Trash2 } from "lucide-react";
import { api } from "@/lib/api";
import type { Activity } from "@/lib/activity";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";

type Decision = { enabled: boolean } | { through: number };

export function CollectionControls({ id, data }: { id: string; data: Activity }) {
  const client = useQueryClient();
  const enabled = data.consent.enabled;
  const last = data.entries[0]?.id;
  const [decision, setDecision] = useState<Decision>();
  const change = useMutation({
    mutationFn: async (selection: Decision) => {
      if ("enabled" in selection) await api.activityConsent(id, selection.enabled);
      else await api.deleteActivity(id, selection.through);
    },
    onSettled: async () => {
      setDecision(undefined);
      await client.invalidateQueries({ queryKey: ["agentbase"] });
    },
  });
  const removing = decision && "through" in decision;
  const starting = decision && "enabled" in decision && decision.enabled;
  return (
    <Card className="space-y-3">
      <div className="flex flex-wrap gap-3 items-center">
        <div className="flex items-center gap-2 mr-auto">
          <Radio size={17} className="text-ink-muted" />
          <h2 className="font-semibold text-sm">Local collection</h2>
          <Badge variant={enabled ? "success" : "default"}>{enabled ? "Enabled" : "Off"}</Badge>
        </div>
        {last && <Button variant="ghost" size="sm" onClick={() => setDecision({ through: last })}>
          <Trash2 size={14} />Delete activity
        </Button>}
        <Button variant={enabled ? "secondary" : "primary"} size="sm" onClick={() => setDecision({ enabled: !enabled })}>
          {enabled ? "Stop collection" : "Enable collection"}
        </Button>
      </div>
      <p className="text-sm text-ink-muted">Only streams you connect are visible. Up to 2,048 events stay on this machine for seven days, pruned on access.</p>
      {enabled && (
        <details className="text-sm group" open={!last}>
          <summary className="flex gap-1 items-center cursor-pointer font-medium">
            <ChevronDown size={15} className="-rotate-90 group-open:rotate-0" /> Connect a stream
          </summary>
          <div className="space-y-3 pt-3 text-ink-muted">
            <p>In a terminal at this project’s root, set AGENTBASE_BIN to the absolute path of the trusted worker. Append one of these pipes to your own command.</p>
            <div className="grid gap-2">
              <code className="rounded-lg p-3 bg-base text-xs text-ink [overflow-wrap:anywhere]">codex exec --json … | "$AGENTBASE_BIN" observe codex --metadata-only</code>
              <code className="rounded-lg p-3 bg-base text-xs text-ink [overflow-wrap:anywhere]">claude -p --verbose --output-format stream-json … | "$AGENTBASE_BIN" observe claude-code --metadata-only</code>
            </div>
            <p>The pipe consumes standard output and discards message text. Replace … with your usual task. Your runtime still uses its own services and permissions. The reader never launches a task.</p>
          </div>
        </details>
      )}
      {change.error && <p role="alert" className="text-sm text-danger">{change.error.message}</p>}
      <ConfirmDialog open={!!decision} onOpenChange={v => { if (!v && !change.isPending) setDecision(undefined); }}
        title={removing ? "Delete saved activity?" : starting ? "Allow metadata collection?" : "Stop collecting activity?"}
        description={removing
          ? "Delete events through receipt #" + decision.through + ". Newer events and saved configuration stay in place. This cannot be undone."
          : starting
            ? "The local reader keeps pseudonymous IDs, event times, tool and command categories, risk indicators, outcomes and available usage for up to seven days. It checks selected tool inputs for signals such as a sensitive path, then discards prompts, command text, paths and outputs. You can stop and delete activity at any time."
            : "Open readers will lose permission to save events. Previously collected metadata stays until you delete it or retention expires."}
        confirmLabel={removing ? "Delete events" : starting ? "Allow metadata" : "Stop readers"}
        confirmVariant={removing ? "danger" : "primary"}
        loading={change.isPending} onConfirm={() => { if (decision) change.mutate(decision); }} />
    </Card>
  );
}
