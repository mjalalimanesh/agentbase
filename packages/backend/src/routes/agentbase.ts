import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import { AgentBaseError, agentBaseEnabled, projectOperation, type ProjectOperation } from "../services/agentbase.js";

const loopback = new Set(["localhost", "127.0.0.1", "::1", "[::1]", "::ffff:127.0.0.1"]);
const path = "/api/agentbase/projects/:id";
type ProjectRequest = FastifyRequest<{ Params: { id: string } }>;
const isId = (n: unknown): n is number => typeof n === "number" && Number.isSafeInteger(n) && n > 0;

async function run(request: ProjectRequest, reply: FastifyReply, operation: ProjectOperation) {
  try {
    return await projectOperation(request.params.id, operation);
  } catch (error) {
    if (error instanceof AgentBaseError) {
      return reply.code(error.status).send({ error: error.message });
    }
    return reply.code(503).send({ error: "AgentBase is unavailable" });
  }
}

export default async function agentbaseRoutes(app: FastifyInstance) {
  // This plugin inherits the existing Host and x-skillhub-token checks. New
  // endpoints remain local even when the legacy server is explicitly shared.
  app.addHook("onRequest", async (request, reply) => {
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
  });

  app.get(path + "/inventory", async (req: ProjectRequest, reply) => {
    if (!agentBaseEnabled) return { enabled: false };
    return run(req, reply, { type: "inventory" });
  });
  app.get(path + "/settings", async (req: ProjectRequest, reply) => run(req, reply, { type: "settings" }));
  app.get(path + "/history", async (req: ProjectRequest, reply) => run(req, reply, { type: "history" }));
  app.post(path + "/history", async (req: ProjectRequest, reply) => {
    if ((req.body as { capture?: unknown })?.capture !== true) {
      return reply.code(400).send({ error: "Confirm snapshot capture" });
    }
    return run(req, reply, { type: "capture" });
  });
  app.post(path + "/history/compare", async (req: ProjectRequest, reply) => {
    const { from, to } = (req.body ?? {}) as { from?: unknown; to?: unknown };
    if (!isId(from) || (to !== undefined && !isId(to))) {
      return reply.code(400).send({ error: "Invalid snapshot selection" });
    }
    return run(req, reply, { type: "compare", from, to });
  });
  app.delete(path + "/history", async (req: ProjectRequest, reply) => {
    const { through, confirm } = (req.body ?? {}) as { through?: unknown; confirm?: unknown };
    if (!isId(through) || confirm !== true) {
      return reply.code(400).send({ error: "Confirm the history to delete" });
    }
    return run(req, reply, { type: "purge", through });
  });
}
