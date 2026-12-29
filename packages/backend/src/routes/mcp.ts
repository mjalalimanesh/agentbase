import { consumeReview, review, reviewable, publicServer } from "../services/mcp-review.js";
import { requireLocal } from "../services/local-access.js";
import type { FastifyInstance } from "fastify";
import { getMcpServersWithConfig } from "../services/mcp-scanner.js";
import {
  listMcpServerTools,
  startMcpOAuth,
  finishMcpOAuth,
} from "../services/mcp-client.js";
import {
  getMcpAuthEntry,
  setMcpAuthOverrides,
  clearMcpOAuth,
  hasMcpOAuthTokens,
  getServerIdForOAuthState,
} from "../services/mcp-auth.js";

function stringMap(value: unknown): Record<string, string> | undefined {
  if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
  const out: Record<string, string> = Object.create(null);
  for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
    if (typeof v === "string") out[k] = v;
  }
  return Object.keys(out).length ? out : undefined;
}

export default async function mcpRoutes(app: FastifyInstance) {
  app.addHook("onRequest", requireLocal);
  app.setErrorHandler((_error, _request, reply) => reply.code(503).send({ error: "MCP operation unavailable" }));
  app.get("/api/mcp", async (request) => {
    const { agent } = request.query as { agent?: string };
    let servers = await getMcpServersWithConfig();
    if (agent) {
      servers = servers.filter((s) => s.agentId === agent);
    }
    return { servers: servers.map(publicServer), total: servers.length };
  });

  for (const path of ["review", "tools", "oauth/start"] as const) {
    app.post("/api/mcp/" + path, async (request, reply) => {
      const body = (request.body ?? {}) as Record<string, unknown>;
      const { id, ticket, confirm } = body;
      if (typeof id !== "string" || !id) return reply.code(400).send({ error: "Server ID required" });
      const action = path === "review" ? body.action : path === "tools" ? "tools" : "authorize";
      if (action !== "tools" && action !== "authorize") {
        return reply.code(400).send({ error: "Select a live action" });
      }
      const matches = (await getMcpServersWithConfig()).filter(s => s.id === id);
      if (!matches.length) return reply.code(404).send({ error: "MCP declaration changed or unavailable. Scan again." });
      const server = matches[0];
      if (matches.length !== 1 || !(await reviewable(server, action))) {
        return reply.code(403).send({ error: "This source or transport is unavailable for live requests." });
      }
      if (path === "review") return review(server, action);
      if (confirm !== true || Object.keys(body).some(k => !["id", "ticket", "confirm"].includes(k))) {
        return reply.code(400).send({ error: "Confirm one reviewed MCP action" });
      }
      if (!(await consumeReview(server, action, ticket))) {
        return reply.code(409).send({ error: "Review expired or configuration changed. Review again." });
      }
      const startedAt = Date.now();
      const result = action === "tools" ? await listMcpServerTools(server) : await startMcpOAuth(server);
      return { ...result, origin: "agentbase", action, startedAt, finishedAt: Date.now() };
    });
  }

  app.get("/api/mcp/auth/:id", async (request, reply) => {
    const { id } = request.params as { id: string };
    if (!/^[a-f0-9]{64}$/.test(id)) return reply.code(400).send({ error: "Invalid server ID" });
    const entry = await getMcpAuthEntry(id);
    const oauth = await hasMcpOAuthTokens(id);
    return {
      headerCount: Object.keys(entry?.headers ?? {}).length,
      envCount: Object.keys(entry?.env ?? {}).length,
      oauthAuthorized: oauth,
    };
  });

  app.put("/api/mcp/auth/:id", async (request, reply) => {
    const { id } = request.params as { id: string };
    const body = request.body as { headers?: unknown; env?: unknown; confirm?: unknown };
    if (body?.confirm !== true) return reply.code(400).send({ error: "Confirm credential replacement" });
    const serverId = id;
    const servers = await getMcpServersWithConfig();
    if (!servers.find((s) => s.id === serverId)) {
      return reply.code(404).send({ error: "MCP server not found" });
    }
    const entry = await setMcpAuthOverrides(serverId, {
      headers: stringMap(body.headers),
      env: stringMap(body.env),
    });
    return {
      headerCount: Object.keys(entry.headers ?? {}).length,
      envCount: Object.keys(entry.env ?? {}).length,
    };
  });

  app.delete("/api/mcp/auth/:id", async (request, reply) => {
    if ((request.body as { confirm?: unknown })?.confirm !== true) {
      return reply.code(400).send({ error: "Confirm credential deletion" });
    }
    const { id } = request.params as { id: string };
    const serverId = id;
    if (!/^[a-f0-9]{64}$/.test(id)) return reply.code(400).send({ error: "Invalid server ID" });
    await setMcpAuthOverrides(serverId, {});
    await clearMcpOAuth(serverId);
    return { success: true };
  });

  app.post("/api/mcp/oauth/status", async (request, reply) => {
    const { id } = request.body as { id?: unknown };
    if (typeof id !== "string" || !id) {
      return reply.code(400).send({ error: "id is required" });
    }
    return { authorized: await hasMcpOAuthTokens(id) };
  });

  app.get("/oauth/callback", async (request, reply) => {
    const { code, state } = request.query as { code?: string; state?: string };
    if (!code || !state) {
      return reply
        .code(400)
        .type("text/html")
        .send("<h1>Authorization failed</h1><p>Missing code or state.</p>");
    }
    const serverId = getServerIdForOAuthState(state);
    if (!serverId) {
      return reply
        .code(400)
        .type("text/html")
        .send("<h1>Authorization failed</h1><p>Unknown state.</p>");
    }
    const servers = await getMcpServersWithConfig();
    const server = servers.find((s) => s.id === serverId);
    if (!server || !(await reviewable(server, "authorize"))) {
      return reply
        .code(404)
        .type("text/html")
        .send("<h1>Authorization failed</h1><p>MCP server not found.</p>");
    }
    const result = await finishMcpOAuth(server, code);
    if (!result.success) {
      return reply
        .code(500)
        .type("text/html")
        .send(
          "<h1>Authorization failed</h1><p>Verify the server and try again.</p>"
        );
    }
    return reply
      .type("text/html")
      .send(
        "<h1>Authorization complete</h1><p>You can close this tab and return to AgentBase.</p>"
      );
  });
}
