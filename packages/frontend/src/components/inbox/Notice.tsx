import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link, useLocation } from "react-router-dom";
import { Bell, X } from "lucide-react";
import { api } from "@/lib/api";
import { useAppStore } from "@/stores/app";
import { DesktopWatcher } from "@/components/inbox/DesktopAlerts";

// In-app previews and desktop permission are independent. Both use the
// same count-only server projection and per-project eligibility rules.
export function Notice() {
  const { pathname } = useLocation();
  const desktop = useAppStore(s => s.desktopAlerts);
  const [seen, remember] = useState<string[]>([]);
  const query = useQuery({
    queryKey: ["agentbase", "notices"], queryFn: api.notices, refetchInterval: 30000,
    refetchOnReconnect: true, staleTime: 15000, retry: false,
    refetchIntervalInBackground: desktop.mode === "on",
  });
  const data = query.isError ? undefined : query.data;
  const known = new Set(seen);
  const pending = data?.enabled && pathname !== "/inbox" ? data.keys.filter(key => !known.has(key)) : [];
  const dismiss = () => remember(prior => [...prior, ...pending].slice(-8192));
  return <>
    {desktop.mode === "on" && <DesktopWatcher data={data} baseline={desktop.baseline} checkedAt={query.dataUpdatedAt} />}
    {desktop.mode === "on" && (query.isError || data?.enabled === false) && <p role="alert" className="text-sm text-warning px-4 py-2">
      Desktop alerts paused. Waiting for the local service.
    </p>}
    {pending.length > 0 && <div role="status" aria-live="polite" aria-atomic="true" data-notice
      className="bg-surface border-b border-line flex items-center gap-3 justify-center py-2 px-3 text-sm">
      <Bell size={15} className="text-accent shrink-0" />
      <Link to="/inbox" className="font-medium hover:underline" onClick={dismiss}>
        {pending.length} {pending.length === 1 ? "item" : "items"} for review in Inbox
      </Link>
      <button aria-label="Dismiss notifications" className="text-ink-muted hover:text-ink p-1 rounded-md" onClick={dismiss}><X size={16} /></button>
    </div>}
  </>;
}
