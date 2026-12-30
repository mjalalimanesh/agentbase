import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link, useLocation } from "react-router-dom";
import { Bell, X } from "lucide-react";
import { api } from "@/lib/api";

// A single count in the current window. Never persist receipt keys or create
// browser notifications that could expose a project on a lock screen.
export function Notice() {
  const { pathname } = useLocation();
  const [seen, remember] = useState<string[]>([]);
  const query = useQuery({
    queryKey: ["agentbase", "notices"], queryFn: api.notices, refetchInterval: 30000,
    refetchOnReconnect: true, staleTime: 15000, retry: false,
  });
  if (query.isError || !query.data?.enabled || pathname === "/inbox") return null;
  const known = new Set(seen);
  const pending = query.data.keys.filter(key => !known.has(key));
  if (!pending.length) return null;
  const dismiss = () => remember(prior => [...prior, ...pending].slice(-8192));
  return <div role="status" aria-live="polite" aria-atomic="true" data-notice
    className="bg-surface border-b border-line flex items-center gap-3 justify-center py-2 px-3 text-sm">
    <Bell size={15} className="text-accent shrink-0" />
    <Link to="/inbox" className="font-medium hover:underline" onClick={dismiss}>
      {pending.length} {pending.length === 1 ? "item" : "items"} for review in Inbox
    </Link>
    <button aria-label="Dismiss notifications" className="text-ink-muted hover:text-ink p-1 rounded-md" onClick={dismiss}><X size={16} /></button>
  </div>;
}
