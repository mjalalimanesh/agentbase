import { useEffect, useRef } from "react";
import { useAppStore } from "@/stores/app";
import { getAuthToken, initAuth } from "@/lib/api";
import type { WSProgressEvent } from "@/lib/types";

export function useWebSocket() {
  const wsRef = useRef<WebSocket | null>(null);
  const { addProgress, setWsConnected } = useAppStore();

  useEffect(() => {
    let unmounted = false;
    let retry: ReturnType<typeof setTimeout> | undefined;

    async function connect() {
      if (!getAuthToken()) await initAuth();
      if (unmounted) return;
      const token = getAuthToken();
      if (!token) {
        retry = setTimeout(connect, 3000);
        return;
      }
      const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      const ws = new WebSocket(`${protocol}//${window.location.host}/ws`);
      wsRef.current = ws;
      ws.onopen = () => ws.send(token);
      ws.onclose = async event => {
        if (unmounted) return;
        setWsConnected(false);
        if (event.code === 1008 && getAuthToken() === token) await initAuth();
        if (!unmounted) retry = setTimeout(connect, 3000);
      };
      ws.onmessage = event => {
        if (unmounted) return;
        try {
          const data = JSON.parse(event.data) as WSProgressEvent | { type: "connected" };
          if (data.type === "connected") setWsConnected(true);
          else addProgress(data);
        } catch {}
      };
    }

    void connect();

    return () => {
      unmounted = true;
      if (retry) clearTimeout(retry);
      wsRef.current?.close();
      setWsConnected(false);
    };
  }, [addProgress, setWsConnected]);

  return wsRef;
}
