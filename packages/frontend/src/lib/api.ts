import type { ChangeSet, ChangeHistory, BatchPreview, BatchRequest } from "@/lib/changes";
import type * as Traces from "@/lib/traces";
import type * as Inbox from "@/lib/inbox";
import type * as Profiles from "@/lib/profiles";
import type { Health } from "@/lib/health";
import type { ContextReport, PinChange } from "@/lib/context";
import type { Activity, ActivityOverview, Investigation, WorktreeBaseline } from "@/lib/activity";
import type { McpServer, McpReview, SkillFile, SkillFileWriteResult, ProjectRoot, AgentTemplate } from "@/lib/types";
import type { SettingsLayers, CodexReport, HooksReport, EditPreview, ProjectEdit, RecoveryCopy, Comparison, Inventory, InventoryResult, SettingsReport, Snapshot } from "@/lib/agentbase";

export interface DirectoryList {
  revision: string;
  roots: string[];
  unavailable: string[];
  canRestore: boolean;
}
export type DirectoryChange = { type: "replace"; roots: string[] } | { type: "restore" | "forget" };
export interface DirectoryPreview {
  review: string;
  roots: string[];
  added: string[];
  removed: string[];
  forget: boolean;
}

const BASE = "";

function projectEndpoint(project: string, suffix: string) {
  return `/api/agentbase/projects/${encodeURIComponent(project)}/${suffix}`;
}

let authToken: string | null = null;

let pending: Promise<void> | undefined;

export function getAuthToken(): string | null {
  return authToken;
}

export function initAuth(): Promise<void> {
  if (!pending) {
    pending = fetch("/api/auth/token", {
      mode: "same-origin", redirect: "error", cache: "no-store", signal: AbortSignal.timeout(8000),
      headers: { "x-agentbase-client": "browser" },
    }).then(async response => {
      if (!response.ok) throw new Error();
      const { token } = await response.json();
      if (typeof token !== "string" || !/^[a-f0-9]{64}$/.test(token)) throw new Error();
      authToken = token;
    }).catch(() => {
      authToken = null;
    }).finally(() => { pending = undefined; });
  }
  return pending;
}

async function request<T>(path: string, options?: RequestInit, retry = true): Promise<T> {
  const headers: Record<string, string> = {
    ...(options?.body !== undefined ? { "Content-Type": "application/json" } : {}),
    ...(options?.headers as Record<string, string> | undefined),
  };
  const credential = authToken;
  if (credential) headers["x-skillhub-token"] = credential;
  const res = await fetch(`${BASE}${path}`, { ...options, headers, mode: "same-origin", redirect: "error" });
  if (!res.ok) {
    // Only the pre-handler guard sets this marker. Never replay a write for
    // a downstream authentication error or an ambiguous network failure.
    if (retry && res.status === 401 && res.headers.get("X-AgentBase-Auth") === "required") {
      if (credential === authToken) await initAuth();
      if (authToken && authToken !== credential) return request(path, options, false);
    }
    const err = await res.json().catch(() => ({ error: res.statusText }));
    const detail = err.detail ? `: ${String(err.detail).slice(0, 300)}` : "";
    throw new Error(`${err.error || res.statusText}${detail}`);
  }
  return res.json();
}

function profileRequest<T>(project: string, body: object, write = false) {
  return request<T>(projectEndpoint(project, write ? "profiles/write" : "profiles/query"), {
    method: "POST", body: JSON.stringify(write ? { operation: body, confirm: true } : body),
  });
}

const traceEndpoint = (project: string) => projectEndpoint(project, "traces/v1");

export const api = {
  traces: (id: string) => request<Traces.Index>(traceEndpoint(id)),
  trace: (projectId: string, project: string, id: string) =>
    request<Traces.Detail>(traceEndpoint(projectId) + "/query", {
      method: "POST", body: JSON.stringify({ project, id }),
    }),
  previewTrace: (id: string, batch: Traces.Batch) =>
    request<Traces.Preview>(traceEndpoint(id) + "/preview", {
      method: "POST", body: JSON.stringify(batch),
    }),
  importTrace: (id: string, batch: Traces.Batch, review: string) =>
    request<Traces.Summary>(traceEndpoint(id) + "/import", {
      method: "POST", body: JSON.stringify({ batch, review, confirm: true }),
    }),
  deleteTrace: (projectId: string, project: string, { id, revision }: Traces.Summary) =>
    request<{ deleted: true }>(traceEndpoint(projectId), {
      method: "DELETE", body: JSON.stringify({ project, id, revision, confirm: true }),
    }),
  inbox: (project: string) => request<Inbox.Report>(projectEndpoint(project, "inbox")),
  inboxOverview: () => request<Inbox.Overview>("/api/agentbase/inbox"),
  notices: () => request<Inbox.NoticeResponse>("/api/agentbase/notices"),
  updateInbox: (project: string, change: Inbox.Change) =>
    request<Inbox.Report>(projectEndpoint(project, "inbox"), {
      method: "POST", body: JSON.stringify({ change, confirm: true }),
    }),
  profiles: (project: string) => request<Profiles.Library>(projectEndpoint(project, "profiles")),
  profile: (project: string, version: Profiles.Version, compare?: string) =>
    profileRequest<Profiles.Detail>(project, { action: "show", version, compare }),
  reviewProfile: (project: string, draft: Profiles.Draft) =>
    profileRequest<Profiles.Review>(project, { action: "review", draft }),
  saveProfile: (project: string, draft: Profiles.Draft, token: string) =>
    profileRequest<Profiles.Saved>(project, { action: "save", draft, token }, true),
  profilePlan: (project: string, selection: Profiles.Selection) =>
    profileRequest<Profiles.Plan>(project, { action: "preview", selection }),
  profileUndo: (project: string, profile: string) =>
    profileRequest<Profiles.Revert>(project, { action: "revert", profile }),
  changeProfile: (project: string, operation: Profiles.Operation) =>
    profileRequest<Profiles.Result>(project, operation, true),
  activityHome: () => request<ActivityOverview>("/api/agentbase/activity"),
  activity: (project: string) => request<Activity>(projectEndpoint(project, "activity")),
  investigate: (project: string, subject: string, baseline?: string, focus?: string) =>
    request<Investigation>(projectEndpoint(project, "activity/investigate"), {
      method: "POST", body: JSON.stringify({ subject, baseline, focus }),
    }),
  worktreeBaselines: (project: string, subject: string, peer: string) =>
    request<WorktreeBaseline[]>(projectEndpoint(project, "activity/worktrees"), {
      method: "POST", body: JSON.stringify({ subject, peer, confirm: true }),
    }),
  investigateWorktree: (project: string, subject: string, peer: string, baseline: string, focus?: string) =>
    request<Investigation>(projectEndpoint(project, "activity/worktrees"), {
      method: "POST", body: JSON.stringify({ subject, peer, baseline, focus, confirm: true }),
    }),
  activityConsent: (project: string, enabled: boolean, connections = false) =>
    request<Activity["consent"]>(projectEndpoint(project, "activity/consent"), {
      method: "POST", body: JSON.stringify({ enabled, connections, confirm: true }),
    }),
  deleteActivity: (project: string, through: number) =>
    request<{ deleted: number }>(projectEndpoint(project, "activity"), {
      method: "DELETE", body: JSON.stringify({ through, confirm: true }),
    }),
  projectInventory: (project: string) =>
    request<InventoryResult>(projectEndpoint(project, "inventory")),
  settingsLayers: (project: string) => request<SettingsLayers>(projectEndpoint(project, "settings/layers")),
  codexSettings: (project: string) => request<CodexReport>(projectEndpoint(project, "settings/codex")),
  projectHealth: (project: string) => request<Health>(projectEndpoint(project, "health")),
  projectContext: (project: string) => request<ContextReport>(projectEndpoint(project, "context")),
  updatePin: (project: string, change: PinChange) =>
    request<{ updated: true }>(projectEndpoint(project, "context/pins"), {
      method: "POST", body: JSON.stringify({ change, confirm: true }),
    }),
  projectHooks: (project: string) => request<HooksReport>(projectEndpoint(project, "hooks")),
  projectSettings: (project: string) =>
    request<SettingsReport>(projectEndpoint(project, "settings")),
  previewEdit: (project: string, edit: ProjectEdit) =>
    request<EditPreview>(projectEndpoint(project, "settings/preview"), {
      method: "POST", body: JSON.stringify({ edit }),
    }),
  applyEdit: (project: string, edit: ProjectEdit, token: string) =>
    request<RecoveryCopy>(projectEndpoint(project, "settings/apply"), {
      method: "POST", body: JSON.stringify({ edit, token, confirm: true }),
    }),
  changeSets: (project: string) => request<ChangeHistory>(projectEndpoint(project, "changes")),
  previewChanges: (project: string, draft: BatchRequest) =>
    request<BatchPreview>(projectEndpoint(project, "changes/preview"), {
      method: "POST", body: JSON.stringify(draft),
    }),
  applyChanges: (project: string, draft: BatchRequest, token: string) =>
    request<ChangeSet>(projectEndpoint(project, "changes/apply"), {
      method: "POST", body: JSON.stringify({ request: draft, token, confirm: true }),
    }),
  deleteChanges: (project: string, id: string) =>
    request<{ deleted: true }>(projectEndpoint(project, "changes"), {
      method: "DELETE", body: JSON.stringify({ id, confirm: true }),
    }),
  backups: (project: string) =>
    request<RecoveryCopy[]>(projectEndpoint(project, "settings/backups")),
  deleteBackup: (project: string, id: string) =>
    request<{ deleted: true }>(projectEndpoint(project, "settings/backups"), {
      method: "DELETE", body: JSON.stringify({ id, confirm: true }),
    }),
  projectHistory: (project: string) =>
    request<Snapshot[]>(projectEndpoint(project, "history")),
  captureSnapshot: (project: string) =>
    request<{ snapshot: Snapshot; inventory: Inventory }>(projectEndpoint(project, "history"), {
      method: "POST", body: JSON.stringify({ capture: true }),
    }),
  captureWorktree: (project: string) =>
    request<{ snapshot: Snapshot; inventory: Inventory }>(projectEndpoint(project, "history/worktree"), {
      method: "POST", body: JSON.stringify({ capture: true, confirm: true }),
    }),
  compareSnapshots: (project: string, from: number, to?: number) =>
    request<Comparison>(projectEndpoint(project, "history/compare"), {
      method: "POST", body: JSON.stringify({ from, to }),
    }),
  purgeSnapshots: (project: string, through: number) =>
    request<{ deleted: number }>(projectEndpoint(project, "history"), {
      method: "DELETE", body: JSON.stringify({ confirm: true, through }),
    }),

  health: () => request<{ status: string }>("/api/health"),

  getAgents: () =>
    request<{ agents: Array<{ id: string; name: string; detected: boolean; skillCount: number; pluginCount: number; mcpCount: number; icon: string }> }>("/api/agents"),

  getAgentSkills: (agentId: string) =>
    request<{ agent: any; skills: any[] }>(`/api/agents/${agentId}/skills`),

  getSkillDetail: (agentId: string, skillName: string, project?: string) =>
    request<{ skill: any; content: string }>(
      `/api/agents/${agentId}/skills/${skillName}${project ? `?project=${encodeURIComponent(project)}` : ""}`
    ),

  getSkillFiles: (agentId: string, skillName: string, project?: string) =>
    request<{ files: SkillFile[] }>(
      `/api/agents/${agentId}/skills/${encodeURIComponent(skillName)}/files${project ? `?project=${encodeURIComponent(project)}` : ""}`
    ),

  getSkillFileContent: (agentId: string, skillName: string, path: string, project?: string) => {
    const qs = new URLSearchParams({ path });
    if (project) qs.set("project", project);
    return request<{ content: string | null; isBinary: boolean }>(
      `/api/agents/${agentId}/skills/${encodeURIComponent(skillName)}/files/content?${qs.toString()}`
    );
  },

  saveSkillFileContent: (
    agentId: string,
    skillName: string,
    path: string,
    content: string,
    syncToInstances?: boolean,
    project?: string
  ) =>
    request<{ success: boolean; results?: SkillFileWriteResult[] }>(
      `/api/agents/${agentId}/skills/${encodeURIComponent(skillName)}/files/content${project ? `?project=${encodeURIComponent(project)}` : ""}`,
      {
        method: "PUT",
        body: JSON.stringify({ path, content, syncToInstances }),
      }
    ),

  getSkills: (params?: { agent?: string; scope?: string }) => {
    const qs = new URLSearchParams();
    if (params?.agent) qs.set("agent", params.agent);
    if (params?.scope) qs.set("scope", params.scope);
    const q = qs.toString();
    return request<{ skills: any[]; total: number }>(`/api/skills${q ? `?${q}` : ""}`);
  },

  getProjects: () =>
    request<{ projects: ProjectRoot[]; total: number }>("/api/projects"),

  getSkillOverlaps: (agent?: string) => {
    const qs = agent ? `?agent=${encodeURIComponent(agent)}` : "";
    return request<{ groups: Array<{ agentId: string; agentName: string; reason: "identical" | "similar"; similarity: number; skills: any[] }> }>(`/api/skills/overlaps${qs}`);
  },

  installSkill: (body: {
    source: string;
    skill: string;
    agents: string[];
    global?: boolean;
    copy?: boolean;
  }) =>
    request<any>("/api/skills/install", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  removeSkill: (body: { skill: string; agents: string[]; skillPath?: string }) =>
    request<any>("/api/skills/remove", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  updateSkill: (body: { skills?: string[]; global?: boolean }) =>
    request<any>("/api/skills/update", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  copySkill: (body: {
    skillPath: string;
    targetAgents: string[];
    method?: "copy" | "symlink";
  }) =>
    request<{ results: Array<{ agent: string; success: boolean; error?: string }> }>("/api/skills/copy", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  searchSkills: (q: string) =>
    request<{ skills: any[] }>(`/api/skills/search?q=${encodeURIComponent(q)}`),

  getTrending: () =>
    request<{ skills: any[] }>("/api/skills/trending"),

  getCurated: () =>
    request<{ skills: any[] }>("/api/skills/curated"),

  getConfig: () => request<any>("/api/config"),

  updatePreferences: (preferences: Record<string, unknown>) =>
    request<unknown>("/api/preferences", {
      method: "PUT",
      body: JSON.stringify(preferences),
    }),

  directories: () => request<DirectoryList>("/api/agentbase/directories"),
  previewDirectories: (revision: string, change: DirectoryChange) =>
    request<DirectoryPreview>("/api/agentbase/directories/preview", {
      method: "POST", body: JSON.stringify({ revision, change }),
    }),
  applyDirectories: (revision: string, change: DirectoryChange, review: string) =>
    request<DirectoryList>("/api/agentbase/directories/apply", {
      method: "POST", body: JSON.stringify({ revision, change, review, confirm: true }),
    }),

  browse: (path: string) =>
    request<{ path: string; parent: string; directories: string[] }>(
      `/api/browse?path=${encodeURIComponent(path)}`
    ),

  pickFolder: () => request<{ path: string }>("/api/browse/pick"),

  addPlugin: (plugin: any) =>
    request<any>("/api/plugins", {
      method: "POST",
      body: JSON.stringify(plugin),
    }),

  removePlugin: (type: string, name: string) =>
    request<any>(`/api/plugins/${type}/${name}`, { method: "DELETE" }),

  getInstalledPlugins: () =>
    request<{ plugins: Array<{ id: string; name: string; agentId: string; agentName: string; skillCount: number; skills: Array<{ name: string; path: string; description: string; frontmatter: Record<string, unknown> }>; version?: string; description?: string }> }>("/api/installed-plugins"),

  getMcpServers: (agent?: string) => {
    const qs = agent ? `?agent=${encodeURIComponent(agent)}` : "";
    return request<{ servers: McpServer[]; total: number }>(`/api/mcp${qs}`);
  },

  reviewMcp: (id: string, action: McpReview["action"]) =>
    request<McpReview>("/api/mcp/review", { method: "POST", body: JSON.stringify({ id, action }) }),

  getMcpTools: ({ server, ticket }: McpReview) =>
    request<{ serverId: string; origin: "agentbase"; finishedAt: number; tools: Array<{ name: string; description?: string }>; error?: string; authRequired?: boolean }>("/api/mcp/tools", {
      method: "POST",
      body: JSON.stringify({ id: server.id, ticket, confirm: true }),
    }),

  getMcpAuth: (id: string) =>
    request<{ headerCount: number; envCount: number; oauthAuthorized: boolean }>(`/api/mcp/auth/${encodeURIComponent(id)}`),

  setMcpAuth: (id: string, body: { headers?: Record<string, string>; env?: Record<string, string> }) =>
    request<{ headerCount: number; envCount: number }>(`/api/mcp/auth/${encodeURIComponent(id)}`, {
      method: "PUT",
      body: JSON.stringify({ ...body, confirm: true }),
    }),

  clearMcpAuth: (id: string) =>
    request<{ success: boolean }>(`/api/mcp/auth/${encodeURIComponent(id)}`, {
      method: "DELETE",
      body: JSON.stringify({ confirm: true }),
    }),

  startMcpOAuth: ({server, ticket}: McpReview) =>
    request<{ authorized: boolean; authorizationUrl?: string; error?: string }>("/api/mcp/oauth/start", {
      method: "POST",
      body: JSON.stringify({ id: server.id, ticket, confirm: true }),
    }),

  getMcpOAuthStatus: (id: string) =>
    request<{ authorized: boolean }>("/api/mcp/oauth/status", {
      method: "POST",
      body: JSON.stringify({ id }),
    }),

  getMemories: (params?: { tool?: string; scope?: string; project?: string }) => {
    const qs = new URLSearchParams();
    if (params?.tool) qs.set("tool", params.tool);
    if (params?.scope) qs.set("scope", params.scope);
    if (params?.project) qs.set("project", params.project);
    const q = qs.toString();
    return request<{ memories: any[]; total: number }>(`/api/memories${q ? `?${q}` : ""}`);
  },

  getMemoryContent: (path: string) =>
    request<{ content: string }>(`/api/memories/content?path=${encodeURIComponent(path)}`),

  saveMemoryContent: (path: string, content: string) =>
    request<{ success: boolean }>("/api/memories/content", {
      method: "PUT",
      body: JSON.stringify({ path, content }),
    }),

  getInstructions: (params?: { tool?: string; scope?: string; project?: string }) => {
    const qs = new URLSearchParams();
    if (params?.tool) qs.set("tool", params.tool);
    if (params?.scope) qs.set("scope", params.scope);
    if (params?.project) qs.set("project", params.project);
    const q = qs.toString();
    return request<{ instructions: any[]; total: number }>(`/api/instructions${q ? `?${q}` : ""}`);
  },

  getInstructionContent: (path: string) =>
    request<{ content: string }>(`/api/instructions/content?path=${encodeURIComponent(path)}`),

  saveInstructionContent: (path: string, content: string) =>
    request<{ success: boolean }>("/api/instructions/content", {
      method: "PUT",
      body: JSON.stringify({ path, content }),
    }),

  getTemplates: () =>
    request<{ templates: AgentTemplate[]; total: number }>("/api/templates"),

  createTemplate: (body: { name: string; description: string; content: string }) =>
    request<AgentTemplate>("/api/templates", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  updateTemplate: (id: string, body: { name: string; description: string; content: string }) =>
    request<AgentTemplate>(`/api/templates/${encodeURIComponent(id)}`, {
      method: "PUT",
      body: JSON.stringify(body),
    }),

  deleteTemplate: (id: string) =>
    request<{ success: boolean }>(`/api/templates/${encodeURIComponent(id)}`, {
      method: "DELETE",
    }),

  applyTemplate: (body: {
    id?: string;
    content?: string;
    targetPath: string;
    alsoClaude?: boolean;
    force?: boolean;
  }) =>
    request<{ success: boolean; written: string[] }>("/api/templates/apply", {
      method: "POST",
      body: JSON.stringify(body),
    }),
};
