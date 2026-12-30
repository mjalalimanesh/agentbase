import type { FastifyReply, FastifyRequest } from "fastify";
import type { IncomingHttpHeaders } from "node:http";

const peers = new Set(["127.0.0.1", "::1", "::ffff:127.0.0.1"]);
const binds = new Set(["127.0.0.1", "::1", "localhost"]);

export function localBind() {
  const bind = (process.env.HOST || "127.0.0.1").trim().toLowerCase();
  if (!binds.has(bind)) throw new Error("AgentBase requires a loopback HOST.");
  return bind;
}

export function localPeer(ip: string | undefined) {
  return !!ip && peers.has(ip);
}

export function localHost(host: string | undefined) {
  const port = Number(process.env.PORT) || 3742;
  const value = host?.toLowerCase();
  return ["localhost", "127.0.0.1", "[::1]"].some(name =>
    value === name + ":" + port || (port === 80 && value === name));
}

export function allowedOrigin({ origin, host }: IncomingHttpHeaders) {
  if (!origin || !localHost(host)) return false;
  if (origin === "http://" + host) return true;
  return process.env.AGENTBASE_DEV_PROXY === "1" &&
    (origin === "http://localhost:5173" || origin === "http://127.0.0.1:5173");
}

export async function requireLocal(request: FastifyRequest, reply: FastifyReply) {
  reply.header("Cache-Control", "no-store");
  if (!localPeer(request.ip) || !localHost(request.headers.host)) {
    return reply.code(403).send({ error: "Local access required" });
  }
  if (request.headers.origin !== undefined && !allowedOrigin(request.headers)) {
    return reply.code(403).send({ error: "Invalid origin" });
  }
}
