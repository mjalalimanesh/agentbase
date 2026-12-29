import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { SSEClientTransport } from "@modelcontextprotocol/sdk/client/sse.js";
import type { Transport } from "@modelcontextprotocol/sdk/shared/transport.js";
import { auth, UnauthorizedError } from "@modelcontextprotocol/sdk/client/auth.js";
import { expandHome } from "./scanner.js";
import type { McpServer } from "./mcp-scanner.js";
import {
  getMcpAuthEntry,
  createOAuthProvider,
  getPendingOAuthUrl,
  clearPendingOAuthUrl,
} from "./mcp-auth.js";

const LIST_TIMEOUT_MS = 20000;

export interface McpToolInfo {
  name: string;
  description?: string;
}

export interface McpToolsResult {
  serverId: string;
  tools: McpToolInfo[];
  error?: string;
  authRequired?: boolean;
  authorizationUrl?: string;
}

export interface McpOAuthStartResult {
  authorized: boolean;
  authorizationUrl?: string;
  error?: string;
}

function mergeOverrides(
  config: Record<string, string> | undefined,
  overrides: Record<string, string> | undefined
): Record<string, string> | undefined {
  const merged = { ...(config ?? {}), ...(overrides ?? {}) };
  return Object.keys(merged).length ? merged : undefined;
}

interface BuildTransportOptions {
  headers?: Record<string, string>;
  env?: Record<string, string>;
  authProvider?: ReturnType<typeof createOAuthProvider>;
}

function buildTransport(server: McpServer, opts: BuildTransportOptions): Transport {
  if (server.transport === "stdio") {
    if (!server.command || process.platform === "win32") throw new Error("Unsupported MCP command");
    // Keep the SDK's small default environment plus explicitly configured names.
    return new StdioClientTransport({
      command: server.command,
      args: server.args ?? [],
      env: opts.env,
      cwd: server.cwd ?? server.projectRoot ?? expandHome("~"),
      stderr: "ignore",
    });
  }

  if ((server.transport === "http" || server.transport === "sse") && server.url) {
    const url = new URL(server.url);
    const requestInit = opts.headers
      ? { headers: opts.headers, redirect: "error" as const }
      : { redirect: "error" as const };
    const authProvider = opts.authProvider;
    if (server.transport === "http") {
      return new StreamableHTTPClientTransport(url, { requestInit, authProvider });
    }
    return new SSEClientTransport(url, { requestInit, authProvider });
  }

  throw new Error(
    server.transport === "unknown" && server.url
      ? "Cannot determine transport for this server"
      : "Server has no usable command or URL"
  );
}

async function resolveAuth(server: McpServer) {
  const stored = await getMcpAuthEntry(server.id);
  return {
    headers: mergeOverrides(server.headers, stored?.headers),
    env: mergeOverrides(server.env, stored?.env),
    authorized: !!stored?.oauth?.tokens?.access_token,
  };
}

export async function listMcpServerTools(server: McpServer): Promise<McpToolsResult> {
  const client = new Client({ name: "agentbase", version: "0.1.0" });
  let transport: Transport;

  const { headers, env, authorized } = await resolveAuth(server);

  if (server.transport === "http" || server.transport === "sse") {
    clearPendingOAuthUrl(server.id);
    transport = buildTransport(server, {
      headers,
      authProvider: authorized ? createOAuthProvider(server.id) : undefined,
    });
  } else {
    transport = buildTransport(server, { headers, env });
  }

  const timeout = setTimeout(() => {
    transport.close().catch(() => {});
  }, LIST_TIMEOUT_MS);

  try {
    await client.connect(transport);
    const result = await client.listTools();
    return {
      serverId: server.id,
      tools: result.tools.slice(0, 500).map((t) => ({
        name: t.name.slice(0, 160),
        description: t.description?.slice(0, 1024),
      })),
    };
  } catch (err) {
    const authorizationUrl = getPendingOAuthUrl(server.id);
    clearPendingOAuthUrl(server.id);
    if (err instanceof UnauthorizedError || authorizationUrl || (err && typeof err === "object" && "code" in err && err.code === 401)) {
      return {
        serverId: server.id,
        tools: [],
        authRequired: true,
      };
    }
    return {
      serverId: server.id,
      tools: [],
      error: "AgentBase could not complete the MCP request. Verify the server and authorization.",
    };
  } finally {
    clearTimeout(timeout);
    await client.close().catch(() => {});
  }
}

export async function startMcpOAuth(server: McpServer): Promise<McpOAuthStartResult> {
  if (server.transport !== "http" && server.transport !== "sse") {
    return { authorized: false, error: "OAuth is only supported for HTTP/SSE servers" };
  }
  if (!server.url) {
    return { authorized: false, error: "Server has no URL" };
  }

  const client = new Client({ name: "agentbase", version: "0.1.0" });
  clearPendingOAuthUrl(server.id);
  const transport = buildTransport(server, {
    headers: (await resolveAuth(server)).headers,
    authProvider: createOAuthProvider(server.id),
  });

  const timeout = setTimeout(() => {
    transport.close().catch(() => {});
  }, LIST_TIMEOUT_MS);

  try {
    await client.connect(transport);
    return { authorized: true };
  } catch {
    const authorizationUrl = getPendingOAuthUrl(server.id);
    if (authorizationUrl) {
      return { authorized: false, authorizationUrl };
    }
    return {
      authorized: false,
      error: "AgentBase could not complete the MCP request. Verify the server and authorization.",
    };
  } finally {
    clearTimeout(timeout);
    await client.close().catch(() => {});
  }
}

export async function finishMcpOAuth(
  server: McpServer,
  authorizationCode: string
): Promise<{ success: boolean; error?: string }> {
  if (!server.url) {
    return { success: false, error: "Server has no URL" };
  }
  try {
    const provider = createOAuthProvider(server.id);
    await auth(provider, {
      serverUrl: new URL(server.url),
      authorizationCode,
    });
    clearPendingOAuthUrl(server.id);

    return { success: true };
  } catch {
    return {
      success: false,
      error: "AgentBase could not complete the MCP request. Verify the server and authorization.",
    };
  }
}
