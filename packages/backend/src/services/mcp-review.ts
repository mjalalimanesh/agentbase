// Host boundary for the existing MCP SDK. Listing and reviewing declarations
// must never construct a transport or contact an authorization provider.
import { createHash, randomBytes } from "node:crypto";
import { dirname } from "node:path";
import { realpath } from "node:fs/promises";
import { getMcpAuthEntry } from "./mcp-auth.js";
import type { McpServer } from "./mcp-scanner.js";
import { getTrustedDirs } from "./trusted-dirs.js";

export type LiveAction = "tools" | "authorize";
const expiresIn = 2 * 60_000;
const pending = new Map<string, { expires: number; revision: string }>();

function endpoint(server: McpServer) {
  if (server.transport === "stdio") return undefined;
  try {
    const url = new URL(server.url ?? "");
    if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) return undefined;
    return url.origin;
  } catch {
    return undefined;
  }
}

export function publicServer(server: McpServer) {
  const { id, name, agentId, agentName, scope, projectId, projectName, sourceFile, transport, enabled, tools } = server;
  const launcher = ["node", "npx", "uvx", "uv", "python", "python3", "bun", "docker", "sh", "bash"]
    .find(n => n === server.command);
  return {
    id, name, agentId, agentName, scope, projectId, projectName, sourceFile, transport, enabled, tools,
    origin: endpoint(server),
    launcher: server.command ? launcher ?? "Custom executable" : undefined,
    arguments: server.args?.length ?? 0,
    customDirectory: !!server.cwd,
    environment: Object.keys(server.env ?? {}).length,
    headers: Object.keys(server.headers ?? {}).length,
  };
}

export async function reviewable(server: McpServer, action: LiveAction) {
  if (server.enabled === false) return false;
  if (server.projectRoot) {
    const parent = dirname(server.projectRoot);
    if (!(await getTrustedDirs()).includes(parent) ||
      await realpath(server.projectRoot).catch(() => undefined) !== server.projectRoot) return false;
  }
  if (await realpath(server.sourceFile).catch(() => undefined) !== server.sourceFile) return false;
  if (server.transport === "stdio") {
    // The Windows command shim adds an unreviewed shell interpretation.
    return process.platform !== "win32" && action === "tools" && !!server.command && !server.url &&
      (!server.raw.args || (Array.isArray(server.raw.args) && server.raw.args.every(v => typeof v === "string")));
  }
  return (server.transport === "http" || server.transport === "sse") &&
    !server.raw.command && !!endpoint(server);
}

async function target(server: McpServer, action: LiveAction) {
  const credentials = await getMcpAuthEntry(server.id);
  return {
    revision: createHash("sha256").update(JSON.stringify([server.id, action, credentials])).digest("hex"),
    overrides: Object.keys(credentials?.headers ?? {}).length + Object.keys(credentials?.env ?? {}).length,
    oauth: !!credentials?.oauth?.tokens?.access_token,
  };
}

export async function review(server: McpServer, action: LiveAction, now = Date.now()) {
  const { revision, overrides, oauth } = await target(server, action);
  for (const [key, item] of pending) if (item.expires <= now) pending.delete(key);
  if (pending.size >= 128) pending.delete(pending.keys().next().value!);
  const ticket = randomBytes(32).toString("hex");
  const expires = now + expiresIn;
  pending.set(ticket, { expires, revision });
  return { ticket, expires, action, server: publicServer(server), overrides, oauth };
}

export async function consumeReview(server: McpServer, action: LiveAction, ticket: unknown, now = Date.now()) {
  if (typeof ticket !== "string") return false;
  const consent = pending.get(ticket);
  pending.delete(ticket);
  return !!consent && consent.expires > now && consent.revision === (await target(server, action)).revision;
}
