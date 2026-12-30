import { Suspense } from "react";
import { Outlet, useLocation } from "react-router-dom";
import { Notice } from "@/components/inbox/Notice";
import { Sidebar } from "./Sidebar";
import { useWebSocket } from "@/hooks/useWebSocket";
import { Toaster } from "@/components/ui/toaster";

export function Layout() {
  useWebSocket();
  const location = useLocation();

  return (
    <div className="min-h-screen">
      <Sidebar />
      <main className="md:ml-56 min-h-screen">
        <Notice />
        <div
          key={location.pathname}
          className="max-w-6xl mx-auto px-4 py-5 sm:p-8 animate-in fade-in duration-200"
        >
          <Suspense fallback={<p role="status" className="text-sm text-ink-muted">Loading view…</p>}><Outlet /></Suspense>
        </div>
      </main>
      <Toaster />
    </div>
  );
}
