import type { FastifyInstance, FastifyReply, FastifyRequest } from "fastify";
import { AgentBaseError, agentBaseOverview, agentBaseEnabled, directoryOperation, projectOperation, type ProjectOperation } from "../services/agentbase.js";

const path = "/api/agentbase/projects/:id";
type ProjectRequest = FastifyRequest<{ Params: { id: string } }>;
const isId = (n: unknown): n is number => typeof n === "number" && Number.isSafeInteger(n) && n > 0;

// A completed request body can close before a worker slot is available.
// Watch the response socket for an actual client disconnect.
function clientSignal(reply: FastifyReply): AbortSignal {
  const controller = new AbortController();
  if (reply.raw.destroyed) controller.abort();
  else reply.raw.once("close", () => controller.abort());
  return controller.signal;
}

async function run(request: ProjectRequest, reply: FastifyReply, operation: ProjectOperation) {
  try {
    return await projectOperation(request.params.id, operation, clientSignal(reply));
  } catch (error) {
    if (error instanceof AgentBaseError) {
      return reply.code(error.status).send({ error: error.message });
    }
    return reply.code(503).send({ error: "AgentBase is unavailable" });
  }
}

export default async function agentbaseRoutes(app: FastifyInstance) {

  const directories = "/api/agentbase/directories";
  const directoryRequest = async (reply: FastifyReply, operation: unknown) => {
    reply.header("Cache-Control", "no-store");
    try { return await directoryOperation(operation, clientSignal(reply)); }
    catch (error) {
      if (error instanceof AgentBaseError) return reply.code(error.status).send({ error: error.message });
      return reply.code(503).send({ error: "Directory review unavailable" });
    }
  };
  app.get(directories, async (_, reply) => directoryRequest(reply, { type: "list" }));
  app.post(directories + "/preview", async (req, reply) => {
    const { revision, change } = (req.body ?? {}) as Record<string, unknown>;
    return directoryRequest(reply, { type: "preview", revision, change });
  });
  app.post(directories + "/apply", async (req, reply) => {
    const { revision, change, review, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true) return reply.code(400).send({ error: "Confirm the reviewed directory list" });
    return directoryRequest(reply, { type: "apply", revision, change, review, confirm });
  });

  app.get("/api/agentbase/activity", async (_req, reply) => {
    try { return await agentBaseOverview("activity", clientSignal(reply)); }
    catch { return reply.code(503).send({ error: "Activity unavailable" }); }
  });
  app.get("/api/agentbase/notices", async (_req, reply) => {
    try { return await agentBaseOverview("notices", clientSignal(reply)); }
    catch { return reply.code(503).send({ error: "Notices unavailable" }); }
  });
  app.get("/api/agentbase/inbox", async (_req, reply) => {
    try { return await agentBaseOverview("inbox", clientSignal(reply)); }
    catch { return reply.code(503).send({ error: "Inbox unavailable" }); }
  });
  app.get(path + "/inbox", async (req: ProjectRequest, reply) => run(req, reply, { type: "inbox" }));
  app.post(path + "/inbox", async (req: ProjectRequest, reply) => {
    const { change, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true || !change || typeof change !== "object") {
      return reply.code(400).send({ error: "Confirm this inbox change" });
    }
    return run(req, reply, { type: "updateInbox", change });
  });
  app.get(path + "/inventory", async (req: ProjectRequest, reply) => {
    if (!agentBaseEnabled) return { enabled: false };
    return run(req, reply, { type: "inventory" });
  });
  app.get(path + "/health", async (req: ProjectRequest, reply) => run(req, reply, { type: "health" }));
  app.get(path + "/context", async (req: ProjectRequest, reply) => run(req, reply, { type: "context" }));
  app.post(path + "/context/pins", async (req: ProjectRequest, reply) => {
    const { change, confirm } = (req.body ?? {}) as { change?: unknown; confirm?: unknown };
    if (confirm !== true || !change || typeof change !== "object" ||
      !Object.hasOwn(change, "approved") || !Object.hasOwn(change, "previous")) {
      return reply.code(400).send({ error: "Confirm the reviewed pin" });
    }
    return run(req, reply, { type: "updatePin", change });
  });
  app.get(path + "/hooks", async (req: ProjectRequest, reply) => run(req, reply, { type: "hooks" }));
  app.get(path + "/settings/layers", async (req: ProjectRequest, reply) => run(req, reply, { type: "settingsLayers" }));
  app.get(path + "/settings/codex", async (req: ProjectRequest, reply) => run(req, reply, { type: "codexSettings" }));
  app.get(path + "/settings", async (req: ProjectRequest, reply) => run(req, reply, { type: "settings" }));
  app.post(path + "/settings/preview", async (req: ProjectRequest, reply) => {
    const { edit } = (req.body ?? {}) as { edit?: unknown };
    return run(req, reply, { type: "previewEdit", edit });
  });
  app.post(path + "/settings/apply", async (req: ProjectRequest, reply) => {
    const { edit, token, confirm } = (req.body ?? {}) as { edit?: unknown; token?: unknown; confirm?: unknown };
    if (confirm !== true || typeof token !== "string" || !/^[a-f0-9]{64}$/.test(token)) {
      return reply.code(400).send({ error: "Confirm a reviewed change" });
    }
    return run(req, reply, { type: "applyEdit", edit, token });
  });
  app.get(path + "/profiles", async (req: ProjectRequest, reply) =>
    run(req, reply, { type: "profileQuery", query: { action: "index" } }));
  app.post(path + "/profiles/query", async (req: ProjectRequest, reply) =>
    run(req, reply, { type: "profileQuery", query: req.body }));
  app.post(path + "/profiles/write", async (req: ProjectRequest, reply) => {
    const { operation, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true || !operation || typeof operation !== "object") {
      return reply.code(400).send({ error: "Confirm the reviewed profile operation" });
    }
    return run(req, reply, { type: "profileWrite", operation });
  });
  app.get(path + "/changes", async (req: ProjectRequest, reply) => run(req, reply, { type: "changeSets" }));
  app.post(path + "/changes/preview", async (req: ProjectRequest, reply) => {
    return run(req, reply, { type: "previewChanges", request: req.body });
  });
  app.post(path + "/changes/apply", async (req: ProjectRequest, reply) => {
    const { request, token, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true || typeof token !== "string" || !/^[a-f0-9]{64}$/.test(token)) {
      return reply.code(400).send({ error: "Confirm a reviewed change set" });
    }
    return run(req, reply, { type: "applyChanges", request, token });
  });
  app.delete(path + "/changes", async (req: ProjectRequest, reply) => {
    const { id, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true || typeof id !== "string" || !/^[a-f0-9]{32}$/.test(id)) {
      return reply.code(400).send({ error: "Confirm the change set to delete" });
    }
    return run(req, reply, { type: "deleteChanges", id });
  });
  app.get(path + "/settings/backups", async (req: ProjectRequest, reply) => run(req, reply, { type: "backups" }));
  app.delete(path + "/settings/backups", async (req: ProjectRequest, reply) => {
    const { id, confirm } = (req.body ?? {}) as { id?: unknown; confirm?: unknown };
    if (confirm !== true || typeof id !== "string" || !/^[a-f0-9]{32}$/.test(id)) {
      return reply.code(400).send({ error: "Confirm the recovery copy to delete" });
    }
    return run(req, reply, { type: "deleteBackup", id });
  });
  const traces = path + "/traces/v1";
  app.get(traces, async (req: ProjectRequest, reply) => run(req, reply, { type: "traces" }));
  app.post(traces + "/query", async (req: ProjectRequest, reply) => {
    const { project, id } = (req.body ?? {}) as Record<string, unknown>;
    return run(req, reply, { type: "showTrace", project, id });
  });
  app.post(traces + "/preview", async (req: ProjectRequest, reply) =>
    run(req, reply, { type: "previewTrace", import: req.body }));
  app.post(traces + "/import", async (req: ProjectRequest, reply) => {
    const { batch, review, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true) return reply.code(400).send({ error: "Confirm the reviewed trace import" });
    return run(req, reply, { type: "importTrace", import: batch, review, confirm });
  });
  app.delete(traces, async (req: ProjectRequest, reply) => {
    const { project, id, revision, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (confirm !== true) return reply.code(400).send({ error: "Confirm the selected trace deletion" });
    return run(req, reply, { type: "deleteTrace", project, id, revision, confirm });
  });
  app.get(path + "/activity", async (req: ProjectRequest, reply) => run(req, reply, { type: "activity" }));
  app.post(path + "/activity/investigate", async (req: ProjectRequest, reply) => {
    const body = (req.body ?? {}) as Record<string, unknown>;
    const { subject, baseline, focus } = body;
    const valid = (s: unknown): s is string => typeof s === "string" && /^[0-9a-f]{64}$/.test(s);
    if (Object.keys(body).some(k => !["subject", "baseline", "focus"].includes(k)) ||
        !valid(subject) || (baseline !== undefined && !valid(baseline)) || (focus !== undefined && !valid(focus))) {
      return reply.code(400).send({ error: "Choose a session and a retained failure" });
    }
    return run(req, reply, { type: "investigate", selection: { subject, baseline, focus } });
  });
  app.post(path + "/activity/worktrees", async (req: ProjectRequest, reply) => {
    const body = (req.body ?? {}) as Record<string, unknown>;
    const { peer, subject, baseline, focus, confirm } = body;
    const valid = (s: unknown): s is string => typeof s === "string" && /^[0-9a-f]{64}$/.test(s);
    if (Object.keys(body).some(k => !["peer", "subject", "baseline", "focus", "confirm"].includes(k)) ||
        confirm !== true || typeof peer !== "string" || !/^[0-9a-z]{1,7}$/.test(peer) || !valid(subject) ||
        (focus !== undefined && (!valid(focus) || !baseline))) {
      return reply.code(400).send({ error: "Confirm the selected worktree and retained failure" });
    }
    if (baseline === undefined) return run(req, reply, { type: "worktreeBaselines", subject, peer, confirm });
    if (!valid(baseline)) return reply.code(400).send({ error: "Choose an eligible worktree baseline" });
    return run(req, reply, { type: "investigateWorktree", selection: { subject, baseline, focus }, peer, confirm });
  });
  app.post(path + "/activity/consent", async (req: ProjectRequest, reply) => {
    const { enabled, connections = false, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (typeof enabled !== "boolean" || typeof connections !== "boolean" || (connections && !enabled) || confirm !== true) {
      return reply.code(400).send({ error: "Confirm the activity collection setting" });
    }
    return run(req, reply, { type: "activityConsent", enabled, connections });
  });
  app.delete(path + "/activity", async (req: ProjectRequest, reply) => {
    const { through, confirm } = (req.body ?? {}) as { through?: unknown; confirm?: unknown };
    if (!isId(through) || confirm !== true) {
      return reply.code(400).send({ error: "Confirm the activity to delete" });
    }
    return run(req, reply, { type: "purgeActivity", through });
  });
  app.get(path + "/history", async (req: ProjectRequest, reply) => run(req, reply, { type: "history" }));
  app.post(path + "/history", async (req: ProjectRequest, reply) => {
    if ((req.body as { capture?: unknown })?.capture !== true) {
      return reply.code(400).send({ error: "Confirm snapshot capture" });
    }
    return run(req, reply, { type: "capture" });
  });
  app.post(path + "/history/worktree", async (req: ProjectRequest, reply) => {
    const { capture, confirm } = (req.body ?? {}) as Record<string, unknown>;
    if (capture !== true || confirm !== true) {
      return reply.code(400).send({ error: "Confirm the additional worktree comparison data" });
    }
    return run(req, reply, { type: "captureWorktree", confirm });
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
