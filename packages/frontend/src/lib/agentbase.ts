export type Evidence = "unknown" | "observed";

interface Presence {
  configuration: Evidence;
  sharedResource: Evidence;
  installation: Evidence;
  activeSession: Evidence;
}

export interface ResourceRef {
  id: string;
  revision: string;
}

export interface ProjectSkill {
  resource: ResourceRef & {
    source: string;
    consumers: { runtime: string; path: string; shared: boolean }[];
  };
  hasScripts: boolean;
  hasAssets: boolean;
  hasReferences: boolean;
}

export interface Inventory {
  observedAt: number;
  workspace: { projectId: string; worktreeId: string | null };
  skills: ProjectSkill[];
  presence: Record<string, Presence>;
  gaps: { path: string; reason: string }[];
  truncated: boolean;
}

export type InventoryResult =
  | { enabled: false }
  | { enabled: true; inventory: Inventory; historySupported: boolean; profilesSupported: boolean };

export interface Snapshot {
  id: number;
  observedAt: number;
  resources: number;
  incomplete: boolean;
  comparable: boolean;
}

export interface Comparison {
  configurationChanges: import("@/lib/health").ConfigurationChange[] | null;
  permissionChanges: { rule: Rule; added: boolean; reviewExpansion: boolean }[] | null;
  beforeAt: number;
  afterAt: number;
  incomplete: boolean;
  changes: {
    kind: "newlyObserved" | "noLongerObserved" | "possibleMove" | "contentChanged" | "consumersChanged" | "layoutChanged";
    before: ResourceRef | null;
    after: ResourceRef | null;
    affected: string[];
    newConsumers: string[];
    scriptsAdded: boolean;
  }[];
}

export type Layer = "user" | "project" | "local";
export type SettingKey = "disableAllHooks" | "showTurnDuration" | "spinnerTipsEnabled";
export interface Rule {
  id: string;
  layer: Layer;
  policy: "allow" | "ask" | "deny";
  tool: "shell" | "read" | "edit" | "network" | "mcp" | "other";
  broad: boolean;
}

export interface SettingsReport {
  observedAt: number;
  editable: boolean;
  sources: Array<{
    layer: Layer;
    path: string;
    status: "missing" | "invalid" | "ambiguous" | "unreadable" | "parsed";
    revision: string | null;
    values: Partial<Record<SettingKey, boolean>>;
    rules: Rule[];
    extendedSyntax: boolean;
    unknownKeys: number;
  }>;
  resolutions: Array<{
    key: SettingKey;
    winner: Layer | null;
    value: boolean | null;
    conflict: boolean;
    incomplete: boolean;
  }>;
}

export const layerName = { user: "User", project: "Shared project", local: "Project local" };
export type EditableLayer = Exclude<Layer, "user">;
export type HookTrigger = "PreToolUse" | "PostToolUse" | "SessionStart" | "Stop";
export type HookMatcher = "any" | "bash" | "read" | "write" | "edit" | "editOrWrite";
export type ScriptDraft = { interpreter: "node" | "python3" | "sh" | "bash"; path: string };
export type HookScript = {
  interpreter: ScriptDraft["interpreter"] | "direct";
  path: string;
  base: "sessionStart" | "runtimeDirectory" | "gitRoot";
  status: "present" | "missing" | "unreadable";
  revision: string | null;
};
export type HookMutation =
  | { action: "add"; trigger: HookTrigger; matcher: HookMatcher; script: ScriptDraft }
  | { action: "change"; id: string; script: ScriptDraft }
  | { action: "remove"; id: string };
export interface Hook {
  id: string;
  revision: string;
  trigger: string;
  matcher: HookMatcher | "custom";
  conditional: boolean;
  conditionTool: HookMatcher | null;
  customDirectory: boolean;
  handler: "command" | "http" | "prompt" | "agent" | "mcp_tool" | "unknown";
  script: HookScript | null;
  editable: boolean;
  unrecognized: boolean;
}
export interface HookSource {
  path: string;
  runtime: "claude-code" | "codex";
  layer: Layer;
  revision: string | null;
  status: SettingsReport["sources"][number]["status"];
  gaps: number;
  truncated: boolean;
  hooks: Hook[];
}
export interface HooksReport { observedAt: number; sources: HookSource[] }

export type ProjectEdit =
  | { operation: "codex"; revision: string; key: CodexField; value: CodexValue }
  | { operation: "hook"; layer: EditableLayer; revision: string; change: HookMutation }
  | { operation: "set"; layer: EditableLayer; key: SettingKey; value: boolean }
  | { operation: "restore" | "reconcile"; layer: EditableLayer; backup: string };

export type EditDelta = {
  kind: "codex"; key: CodexField; before: CodexValue; after: CodexValue;
} | {
  kind: "hook";
  trigger: string;
  matcher: HookMatcher;
  before: HookScript | null;
  after: HookScript | null;
} | {
  kind: "setting";
  key: SettingKey;
  before: boolean | null;
  after: boolean | null;
};

interface RevisionChange {
  layer: EditableLayer;
  before: string;
  after: string;
  delta: EditDelta;
}

export interface EditPreview extends RevisionChange {
  path: string;
  token: string;
  restore: boolean;
}

export interface RecoveryCopy extends RevisionChange {
  id: string;
  createdAt: number;
}

export type CodexField = "sandbox_mode" | "default_permissions" | "approval_policy" |
  "web_search" | "sandbox_workspace_write.network_access" | "features.hooks";
export type CodexValue = "read-only" | "workspace-write" | "danger-full-access" | "on-request" |
  "never" | "cached" | "live" | "enabled" | "disabled" | "custom-profile" | "granular" | "unsupported";
export interface CodexReport {
  observedAt: number;
  mixedPermissions: boolean;
  sources: {
    layer: "user" | "project";
    path: string;
    revision: string | null;
    status: SettingsReport["sources"][number]["status"];
    values: Partial<Record<CodexField, CodexValue>>;
    extraRoots: number | null;
    inlineHooks: boolean;
    mcpCount: number | null;
    hasProfiles: boolean;
  }[];
  resolutions: {
    key: CodexField;
    winner: "user" | "project" | null;
    value: CodexValue | null;
    conflict: boolean;
    incomplete: boolean;
    editable: boolean;
  }[];
}

export interface SettingsLayers {
  observedAt: number;
  integrations: {
    runtime: "opencode" | "pi" | "gemini-cli" | "deepseek-harness" | "cursor" | "github-copilot" |
      "windsurf" | "cline" | "amp" | "continue" | "roo" | "goose" | "antigravity" | "hermes-agent" | "zed" | "warp";
    format: "json" | "jsonc" | "toml" | "yaml" | "opaque";
    sources: {
      path: string;
      layer: Layer;
      priority: number;
      status: SettingsReport["sources"][number]["status"] | "observed";
      revision: string | null;
      counts: Record<string, number | null>;
      values: Record<string, string>;
      extendedSyntax: boolean;
    }[];
    resolutions: {
      key: string;
      scope: "layered" | "user" | "unverifiedProject";
      winner: string | null;
      value: string | null;
      conflict: boolean;
      incomplete: boolean;
    }[];
  }[];
}
