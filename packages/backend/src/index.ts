#!/usr/bin/env node
import Fastify from "fastify";
import fastifyStatic from "@fastify/static";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { localCredentials } from "./services/auth.js";
import { localBind, requireLocal } from "./services/local-access.js";
import { progressFeed } from "./services/progress.js";
import { stopRunningServer, writePidFile, removePidFile } from "./services/lifecycle.js";
import { loadConfig } from "./services/plugins.js";
import { reconcileTrustedDirs } from "./services/trusted-dirs.js";
import agentRoutes from "./routes/agents.js";
import agentbaseRoutes from "./routes/agentbase.js";
import skillRoutes from "./routes/skills.js";
import projectRoutes from "./routes/projects.js";
import configRoutes from "./routes/config.js";
import healthRoutes from "./routes/health.js";
import memoriesRoutes from "./routes/memories.js";
import instructionsRoutes from "./routes/instructions.js";
import templatesRoutes from "./routes/templates.js";
import browseRoutes from "./routes/browse.js";
import authRoutes from "./routes/auth.js";
import mcpRoutes from "./routes/mcp.js";

const __dirname = fileURLToPath(new URL(".", import.meta.url));
const PORT = Number(process.env.PORT) || 3742;
const HOST = localBind();

// `skillhub-local stop` — terminate a running instance and exit before any
// startup work happens.
if (process.argv[2] === "stop") {
  const result = await stopRunningServer(PORT);
  console.log(`\n  ${result.message}\n`);
  process.exit(result.ok ? 0 : 1);
}

// Shell-specific one-liners for launching on a different port
const altPortCommands = (port: number): string[] =>
  process.platform === "win32"
    ? [
        `$env:PORT=${port}; skillhub-local        # PowerShell`,
        `set PORT=${port} && skillhub-local       # cmd.exe`,
      ]
    : [`PORT=${port} skillhub-local`];

// Request logging is opt-in (SKILLHUB_LOG=1 or a log level like "info").
// Default is silent so the CLI doesn't spam the terminal.
const loggerOption = process.env.SKILLHUB_LOG
  ? { level: process.env.SKILLHUB_LOG === "1" ? "info" : process.env.SKILLHUB_LOG }
  : false;
const app = Fastify({ logger: loggerOption, disableRequestLogging: true });
app.addHook("onRequest", requireLocal);
app.addHook("onSend", async (_request, reply) => {
  reply.header("Referrer-Policy", "no-referrer");
  reply.header("X-Content-Type-Options", "nosniff");
  reply.header("Content-Security-Policy", "frame-ancestors 'none'; base-uri 'self'; object-src 'none'");
});
if (loggerOption) {
  app.addHook("onResponse", async (request, reply) => {
    request.log.info({ method: request.method, status: reply.statusCode }, "Local request");
  });
}
const credentials = await localCredentials();

// Trust all configured project directories so previously saved dirs are
// writable without re-confirming them.
const startupConfig = await loadConfig();
await reconcileTrustedDirs(startupConfig.projectDirs || []);

const distPath = process.env.SKILLHUB_FRONTEND_DIST || join(__dirname, "../../frontend/dist");
const isProduction = existsSync(distPath);

// Authenticate API handlers by the matched route, including encoded paths.
// The browser bootstrap has its own same-origin checks.
app.addHook("onRequest", async (request, reply) => {
  const path = request.routeOptions.url ?? request.url.split("?")[0];
  if (!path.startsWith("/api/") || path === "/api/auth/token" || path === "/api/health") return;
  if (credentials.accepts(request.headers["x-skillhub-token"])) return;
  return reply.header("X-AgentBase-Auth", "required").code(401).send({ error: "Unauthorized" });
});
const progress = progressFeed(app.server, credentials.accepts);
app.decorate("wsBroadcast", progress.broadcast);

// Register routes
await app.register(agentRoutes);
await app.register(agentbaseRoutes);
await app.register(skillRoutes);
await app.register(projectRoutes);
await app.register(configRoutes);
await app.register(healthRoutes);
await app.register(memoriesRoutes);
await app.register(instructionsRoutes);
await app.register(templatesRoutes);
await app.register(browseRoutes);
await app.register(authRoutes, { credential: credentials.browser });
await app.register(mcpRoutes);

// Serve frontend in production
if (isProduction) {
  await app.register(fastifyStatic, {
    root: distPath,
    prefix: "/",
    wildcard: false,
  });
  app.setNotFoundHandler((request, reply) => {
    if (!request.url.startsWith("/api/")) {
      return reply.sendFile("index.html");
    }
    return reply.code(404).send({ error: "Not found" });
  });
}

// Start server
try {
  const address = await app.listen({ port: PORT, host: HOST });
  await writePidFile();
  console.log(`\n  AgentBase running at ${address}`);
} catch (err) {
  if ((err as NodeJS.ErrnoException | undefined)?.code !== "EADDRINUSE") throw err;

  // The port is taken. If the thing already answering on it looks like
  // SkillHub itself, a second launch is a no-op — point at it and exit
  // cleanly instead of dumping a stack trace.
  let alreadySkillHub = false;
  try {
    const res = await fetch(`http://127.0.0.1:${PORT}/api/health`, {
      signal: AbortSignal.timeout(1500),
    });
    const body = (await res.json()) as { status?: string };
    alreadySkillHub = res.ok && body?.status === "ok";
  } catch {
    // Not reachable, or not SkillHub-shaped
  }

  if (alreadySkillHub) {
    console.log(`\n  SkillHub Local is already running at http://127.0.0.1:${PORT}`);
    console.log("  Open the URL above in your browser.");
    console.log("  To stop it: skillhub-local stop (or: npm run stop)");
    console.log("  To run a second instance on another port instead:");
    for (const cmd of altPortCommands(PORT + 1)) console.log(`    ${cmd}`);
    console.log("");
    process.exit(0);
  }

  console.error(`\n  Port ${PORT} is already in use by another program.`);
  console.error("  To start SkillHub Local on a different port:");
  for (const cmd of altPortCommands(PORT + 1)) console.error(`    ${cmd}`);
  console.error("");
  process.exit(1);
}

// Graceful shutdown: close the WebSocket server and Fastify, clear the PID
// file. Bounded so a stuck connection can't hang the exit forever.
let shuttingDown = false;
const shutdown = async (signal: string) => {
  if (shuttingDown) return;
  shuttingDown = true;
  console.log(`\n  Received ${signal} — shutting down.`);
  try {
    progress.close();
    await Promise.race([app.close(), new Promise((r) => setTimeout(r, 3000))]);
  } finally {
    removePidFile();
    process.exit(0);
  }
};
process.on("SIGINT", () => void shutdown("SIGINT"));
process.on("SIGTERM", () => void shutdown("SIGTERM"));
