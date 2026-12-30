import type { Server } from "node:http";
import { WebSocket, WebSocketServer } from "ws";
import { allowedOrigin, localPeer } from "./local-access.js";

// The only inbound frame supported by this one-way feed is a credential.
// Even a client that completed the HTTP upgrade receives no data until then.
export function progressFeed(server: Server, accepts: (token: string) => boolean) {
  const wss = new WebSocketServer({ noServer: true, maxPayload: 128, perMessageDeflate: false });
  const authorized = new Set<WebSocket>();

  server.on("upgrade", (request, socket, head) => {
    if (request.url !== "/ws" || !localPeer(request.socket.remoteAddress) ||
        !allowedOrigin(request.headers) || request.headers["sec-websocket-protocol"] !== undefined
        || wss.clients.size >= 64) {
      socket.on("error", () => socket.destroy());
      socket.end("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n");
      return;
    }
    wss.handleUpgrade(request, socket, head, ws => {
      const expiry = setTimeout(() => ws.terminate(), 3000);
      ws.on("message", (data, binary) => {
        if (authorized.has(ws) || binary || !accepts(data.toString())) {
          authorized.delete(ws);
          ws.close(1008);
          return;
        }
        clearTimeout(expiry);
        authorized.add(ws);
        ws.send(JSON.stringify({ type: "connected", message: "AgentBase progress connected" }));
      });
      const forget = () => {
        clearTimeout(expiry);
        authorized.delete(ws);
      };
      ws.on("close", forget);
      ws.on("error", forget);
    });
  });

  return {
    broadcast(data: string) {
      for (const client of authorized) {
        if (client.readyState === WebSocket.OPEN) client.send(data);
      }
    },
    close() {
      for (const client of wss.clients) client.terminate();
      wss.close();
    },
  };
}
