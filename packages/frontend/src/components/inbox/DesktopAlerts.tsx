import { useEffect, useRef } from "react";
import { useNavigate } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { BellRing, ChevronRight } from "lucide-react";
import { api } from "@/lib/api";
import type { NoticeResponse } from "@/lib/inbox";
import { useAppStore } from "@/stores/app";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

const supported = () => window.isSecureContext && typeof window.Notification === "function"
  && typeof window.Notification.requestPermission === "function";

const status = {
  off: "Off",
  on: "On for this tab",
  requesting: "Checking access…",
  blocked: "Browser permission blocked",
  unavailable: "Browser alerts unavailable",
  failed: "Unable to start",
};

export function DesktopSettings() {
  const cache = useQueryClient();
  const { mode } = useAppStore(s => s.desktopAlerts);
  const set = useAppStore(s => s.setDesktopAlerts);
  const available = supported();
  const enable = async () => {
    set({ mode: "requesting" });
    try {
      const permission = Notification.permission === "default"
        ? await Notification.requestPermission() : Notification.permission;
      if (permission !== "granted") return set({ mode: "blocked" });
      // Establish a fresh baseline on each activation. Never notify on backlog.
      const data = await cache.fetchQuery({
        queryKey: ["agentbase", "notices"], queryFn: api.notices, retry: false, staleTime: 0,
      });
      if (useAppStore.getState().desktopAlerts.mode !== "requesting") return;
      if (!data.enabled) return set({ mode: "failed" });
      set({ mode: "on", baseline: data.keys });
    } catch {
      set({ mode: "failed" });
    }
  };
  return <Card className="mb-5 p-0">
    <details className="group text-sm">
      <summary className="p-3 flex gap-2 items-center cursor-pointer">
        <BellRing className="text-ink-muted shrink-0" size={15} />
        <span className="font-medium">Desktop alerts</span>
        <span role="status" className="ml-auto text-xs text-ink-muted">{available ? status[mode] : status.unavailable}</span>
        <ChevronRight size={14} className="shrink-0 group-open:rotate-90 text-ink-muted" />
      </summary>
      <div className="border-t border-line p-4 text-sm space-y-3">
        <p>Show a count for new items while this tab is hidden. This includes all projects with in-app notifications on.
          The count and app name may appear on your lock screen. Project names and evidence stay hidden.</p>
        <p className="text-xs text-ink-muted leading-relaxed">Choose categories, thresholds and quiet hours in each project inbox.
          Alerts stop when you reload or close this tab. Your browser can delay or block delivery.</p>
        {!available || mode === "unavailable" ? <p className="text-warning">Use in-app notifications in this browser.</p>
          : mode === "on" ? <Button size="sm" variant="secondary" onClick={() => set({ mode: "off" })}>Stop desktop alerts</Button>
          : <>
            {mode === "blocked" && <p className="text-warning">Allow notifications in this site’s browser settings to try again.</p>}
            {mode === "failed" && <p className="text-warning">Desktop alerts are off. Check the local service and browser permissions.</p>}
            <Button size="sm" disabled={mode === "requesting"} onClick={enable}>Enable for this tab</Button>
          </>}
      </div>
    </details>
  </Card>;
}

// Mounted only for the lifetime of an explicit opt-in. Local keys never go
// into titles, tags, URLs, web storage, notification data or a service worker.
export function DesktopWatcher({ baseline, data, checkedAt }: {
  baseline: string[]; data: NoticeResponse | undefined; checkedAt: number;
}) {
  const navigate = useNavigate();
  const set = useAppStore(s => s.setDesktopAlerts);
  const known = useRef(new Set(baseline));
  const active = useRef<{ message: Notification; keys: string[] } | null>(null);
  const close = () => {
    const current = active.current;
    active.current = null;
    current?.message.close();
  };
  useEffect(() => {
    function check() {
      if (!supported() || Notification.permission !== "granted") set({ mode: "blocked" });
      if (!document.hidden) close();
    }
    document.addEventListener("visibilitychange", check);
    window.addEventListener("pagehide", close);
    return () => {
      document.removeEventListener("visibilitychange", check);
      window.removeEventListener("pagehide", close);
      close();
    };
  }, [set]);
  useEffect(() => {
    if (!supported() || Notification.permission !== "granted") {
      set({ mode: "blocked" });
      return;
    }
    if (!data?.enabled) {
      close();
      return;
    }
    const keys = new Set(data.keys);
    if (active.current?.keys.some(key => !keys.has(key))) close();
    const fresh = [...keys].filter(key => !known.current.has(key));
    // Keep current receipts at the end so a long-running tab never drops a
    // still-visible receipt when evicting the oldest remembered keys.
    known.current = new Set([...Array.from(known.current).filter(key => !keys.has(key)), ...keys].slice(-8192));
    if (!document.hidden || !fresh.length) return;
    close();
    try {
      const message = new Notification("AgentBase", {
        body: fresh.length + (fresh.length === 1 ? " item" : " items") + " for review in Inbox",
        tag: "agentbase-inbox", silent: true,
      });
      active.current = { message, keys: fresh };
      message.onclick = () => {
        if (active.current?.message !== message) return;
        close();
        window.focus();
        navigate("/inbox");
      };
      message.onerror = () => {
        if (active.current?.message === message) set({ mode: "unavailable" });
      };
      message.onclose = () => {
        if (active.current?.message === message) active.current = null;
      };
    } catch {
      set({ mode: "unavailable" });
    }
  }, [data, checkedAt, navigate, set]);
  return null;
}
