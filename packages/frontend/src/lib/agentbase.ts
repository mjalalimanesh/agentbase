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
  | { enabled: true; inventory: Inventory; historySupported: boolean };

export interface Snapshot {
  id: number;
  observedAt: number;
  resources: number;
  incomplete: boolean;
}

export interface Comparison {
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
export type ProjectEdit =
  | { operation: "set"; layer: EditableLayer; key: SettingKey; value: boolean }
  | { operation: "restore"; layer: EditableLayer; backup: string };

export interface EditDelta {
  kind: "setting";
  key: SettingKey;
  before: boolean | null;
  after: boolean | null;
}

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
