import type { Inventory, Layer, SettingsReport } from "@/lib/agentbase";

export interface ContextDocument {
  runtime: string;
  layer: Layer;
  family: "instruction" | "rule" | "memory";
  path: string;
  id: string;
  status: SettingsReport["sources"][number]["status"];
  revision: string | null;
  bytes: number | null;
  selection: "preferred" | "shadowed" | "empty" | "candidate" | "unknown";
  inferred: boolean;
}

export interface Pin {
  digest: string;
  observedAt: number;
}

export interface PinChange {
  reference: string;
  previous: Pin | null;
  approved: string | null;
}

export type Integrity = "missing" | "matched" | "mismatch" | "unverified";

export interface ContextBundle {
  id: string;
  path: string;
  family: "skill" | "plugin";
  layer: Layer;
  consumers: string[];
  digest: string | null;
  files: number | null;
  origin: "missing" | "local" | "git" | "registry" | "other";
  originId: string | null;
  repository: string | null;
  commit: string | null;
  version: string | null;
  manifests: string[];
  lockDigest: string | null;
  lockIntegrity: Integrity;
  dependencies: {
    name: string;
    kind: "package" | "plugin" | "mcp";
    revision: string | null;
    declared: boolean | null;
  }[];
  partial: boolean;
  pin: Pin | null;
  integrity: Integrity;
}

export interface ContextReport {
  workspace: Inventory["workspace"];
  observedAt: number;
  documents: ContextDocument[];
  bundles: ContextBundle[];
  gaps: number;
  lockStatus: ContextDocument["status"];
  orphanPins: Record<string, Pin>;
  pinSupported: boolean;
}
