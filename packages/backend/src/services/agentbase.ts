import { spawn } from "node:child_process";
import { homedir } from "node:os";
import { dirname, isAbsolute } from "node:path";
import { discoverProjects } from "./projects.js";
import { loadConfig } from "./plugins.js";
import { getTrustedDirs } from "./trusted-dirs.js";

// Only an explicit administrator-supplied absolute path can activate the worker.
// Never search PATH, a project, a local config file or the current directory.
const executable = process.env.AGENTBASE_BIN;
export const agentBaseEnabled = !!executable;
const MAX_RESPONSE = 16 * 1024 * 1024;
const MAX_REQUEST = 1024 * 1024;
const MAX_WORKERS = 4;
const MAX_PENDING = 12;
const MAX_WAIT_MS = 2500;
const waiting = new Set<() => void>();
let running = 0;

export type ProjectOperation =
  | { type: "inventory" | "health" | "history" | "capture" | "settings" | "hooks" | "codexSettings" | "backups" }
  | { type: "activity" | "context" | "settingsLayers" | "inbox" }
  | { type: "traces" }
  | { type: "showTrace"; project: unknown; id: unknown }
  | { type: "previewTrace"; import: unknown }
  | { type: "importTrace"; import: unknown; review: unknown; confirm: true }
  | { type: "deleteTrace"; project: unknown; id: unknown; revision: unknown; confirm: true }
  | { type: "updateInbox"; change: unknown }
  | { type: "updatePin"; change: unknown }
  | { type: "investigate"; selection: { subject: string; baseline?: string; focus?: string } }
  | { type: "captureWorktree"; confirm: true }
  | { type: "worktreeBaselines"; subject: string; peer: string; confirm: true }
  | { type: "investigateWorktree"; peer: string; selection: { subject: string; baseline: string; focus?: string }; confirm: true }
  | { type: "activityConsent"; enabled: boolean; connections: boolean }
  | { type: "purgeActivity"; through: number }
  | { type: "previewEdit"; edit: unknown }
  | { type: "applyEdit"; edit: unknown; token: string }
  | { type: "deleteBackup" | "deleteChanges"; id: string }
  | { type: "changeSets" }
  | { type: "profileQuery"; query: unknown }
  | { type: "profileWrite"; operation: unknown }
  | { type: "previewChanges"; request: unknown }
  | { type: "applyChanges"; request: unknown; token: string }
  | { type: "compare"; from: number; to?: number }
  | { type: "purge"; through: number };

export class AgentBaseError extends Error {
  constructor(public status: number, message: string) { super(message); }
}

function unavailable() {
  return new AgentBaseError(503, "AgentBase is unavailable");
}

// Queue before discovery. A request resumed after a burst must resolve the
// current project and trust settings. It has no authority from an earlier read.
async function withWorker<T>(signal: AbortSignal | undefined, work: () => Promise<T>): Promise<T> {
  if (!executable || !isAbsolute(executable) || signal?.aborted) throw unavailable();
  if (running < MAX_WORKERS) {
    running++;
  } else {
    if (waiting.size >= MAX_PENDING) throw unavailable();
    await new Promise<void>((resolve, reject) => {
      const finish = (admitted: boolean) => {
        if (!waiting.delete(resume)) return;
        clearTimeout(timeout);
        signal?.removeEventListener("abort", cancel);
        if (admitted) resolve();
        else reject(unavailable());
      };
      const resume = () => finish(true);
      const cancel = () => finish(false);
      const timeout = setTimeout(cancel, MAX_WAIT_MS);
      waiting.add(resume);
      signal?.addEventListener("abort", cancel, { once: true });
    });
  }
  try {
    if (signal?.aborted) throw unavailable();
    return await work();
  } finally {
    // Pass the reserved slot directly to the oldest live waiter.
    const next = waiting.values().next();
    if (next.done) running--;
    else next.value();
  }
}

async function runWorker(input: string, signal?: AbortSignal): Promise<unknown> {
  if (!executable || signal?.aborted) throw unavailable();
  if (Buffer.byteLength(input) > MAX_REQUEST) throw new AgentBaseError(413, "Request too large");
  try {
    const home = homedir();
    const text = await new Promise<string>((resolve, reject) => {
      const child = spawn(executable, [], {
        stdio: ["pipe", "pipe", "ignore"],
        shell: false,
        windowsHide: true,
        cwd: home,
        env: {
          HOME: home, USERPROFILE: home, CODEX_HOME: process.env.CODEX_HOME,
          PI_CODING_AGENT_DIR: process.env.PI_CODING_AGENT_DIR,
          DSH_HOME: process.env.DSH_HOME, COPILOT_HOME: process.env.COPILOT_HOME,
          HERMES_HOME: process.env.HERMES_HOME, CLINE_DIR: process.env.CLINE_DIR,
          CLINE_DATA_DIR: process.env.CLINE_DATA_DIR,
        },
        timeout: 15_000,
        killSignal: "SIGKILL",
      });
      let bytes = 0;
      const chunks: Buffer[] = [];
      // Once submitted, an operation runs once, even if its HTTP client
      // disconnects. Keep counting failed children until their pipes close.
      let failed = false;
      child.on("error", () => { failed = true; });
      const stop = () => { failed = true; child.kill("SIGKILL"); };
      child.stdin.on("error", stop);
      child.stdout.on("error", stop);
      child.stdout.on("data", (chunk: Buffer) => {
        bytes += chunk.length;
        if (bytes > MAX_RESPONSE) child.kill("SIGKILL");
        else chunks.push(chunk);
      });
      child.on("close", code => {
        if (failed || code !== 0 || bytes > MAX_RESPONSE) reject(unavailable());
        else resolve(Buffer.concat(chunks).toString("utf8"));
      });
      child.stdin.end(input);
    });
    const result = JSON.parse(text);
    if (result?.version !== 1) throw unavailable();
    if ([400, 403, 404, 409, 422, 503].includes(result.status) && typeof result.error === "string") {
      throw new AgentBaseError(result.status, result.error);
    }
    if (result.data === undefined) throw unavailable();
    return result.data;
  } catch (err) {
    if (err instanceof AgentBaseError) throw err;
    throw unavailable();
  }
}

export function directoryOperation(operation: unknown, signal?: AbortSignal) {
  if (process.platform !== "linux") throw new AgentBaseError(503, "Directory changes require Linux");
  return withWorker(signal, () => runWorker(JSON.stringify({ version: 1, action: "directories", operation }), signal));
}

export function projectOperation(id: string, operation: ProjectOperation, signal?: AbortSignal) {
  return withWorker(signal, () => forProject(id, operation, signal));
}

async function forProject(id: string, operation: ProjectOperation, signal?: AbortSignal) {
  const { projectDirs } = await loadConfig();
  if (!projectDirs.length) throw new AgentBaseError(403, "No trusted project directories");
  const projects = await discoverProjects(projectDirs || []);
  const matches = [...new Set(projects.filter(p => p.id === id).map(p => p.path))];
  if (!matches.length) throw new AgentBaseError(404, "Project not found");
  if (matches.length > 1) throw new AgentBaseError(409, "Ambiguous project ID");
  const project = matches[0];
  const parent = dirname(project);
  if (!(await getTrustedDirs()).includes(parent)) {
    throw new AgentBaseError(403, "Project directory is not trusted");
  }
  if (operation.type === "worktreeBaselines" || operation.type === "investigateWorktree") {
    // Only a discovered, unambiguous sibling in the same trusted directory.
    // The worker verifies the checkout links, history and each grant separately.
    const { peer } = operation;
    const others = [...new Set(projects.filter(p => p.id === peer).map(p => p.path))];
    if (others.length !== 1 || dirname(others[0]) !== parent || others[0] === project) {
      throw new AgentBaseError(403, "Choose another project under the same trusted directory");
    }
    operation = { ...operation, peer: others[0] };
  }
  return runWorker(JSON.stringify({ version: 1, action: "project", parent, project, operation }), signal);
}

type View = "inbox" | "activity" | "notices";
export async function agentBaseOverview(view: View, signal?: AbortSignal) {
  if (!agentBaseEnabled) return { enabled: false };
  return withWorker(signal, () => acrossProjects(view, signal));
}

async function acrossProjects(view: View, signal?: AbortSignal) {
  const { projectDirs } = await loadConfig();
  const trusted = new Set(await getTrustedDirs());
  const projects = [...new Map((await discoverProjects(projectDirs || [])).map(p => [p.path, p])).values()];
  const allowed = projects.filter(p => trusted.has(dirname(p.path)) &&
    projects.filter(other => other.id === p.id).length === 1);
  const roots = allowed.map(p => [dirname(p.path), p.path]);
  const result = await runWorker(JSON.stringify({ version: 1, action: "overview", roots, view }), signal) as {
    observedAt: number; rows: unknown[];
  };
  if (!Array.isArray(result.rows) || result.rows.length !== allowed.length) throw unavailable();
  if (view === "notices") {
    const keys = result.rows.flatMap(row => Array.isArray(row) ? row.filter(key =>
      typeof key === "string" && /^[a-f0-9]{64}$/.test(key)) : []);
    return { enabled: true, keys: [...new Set(keys)] };
  }
  return {
    enabled: true, observedAt: result.observedAt, excluded: projects.length - allowed.length,
    projects: allowed.map(({ id, name }, i) => ({ id, name, [view]: result.rows[i] })),
  };
}
