import type { FastifyReply, FastifyRequest } from "fastify";

const loopback = new Set(["localhost", "127.0.0.1", "::1", "[::1]", "::ffff:127.0.0.1"]);

export async function requireLocal(request: FastifyRequest, reply: FastifyReply) {
  reply.header("Cache-Control", "no-store");
  const bind = (process.env.HOST || "127.0.0.1").trim().toLowerCase();
  if (!loopback.has(bind) || !loopback.has(request.ip)) {
    return reply.code(403).send({ error: "Local access required" });
  }
  const origin = request.headers.origin;
  if (origin && ![`http://${request.headers.host}`, `https://${request.headers.host}`,
    "http://localhost:5173", "http://127.0.0.1:5173"].includes(origin)) {
    return reply.code(403).send({ error: "Invalid origin" });
  }
}
