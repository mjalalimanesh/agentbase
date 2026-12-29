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
