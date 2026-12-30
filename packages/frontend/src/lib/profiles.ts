import type { CodexField, CodexReport, CodexValue, EditableLayer, Layer, SettingKey, SettingsReport } from "@/lib/agentbase";
import type { BatchPreview, ChangeSet } from "@/lib/changes";

export type Family = "skill" | "instruction" | "hook" | "mcp" | "plugin";
export const familyNames: Record<Family, string> = {
  skill: "Skill", instruction: "Instruction", hook: "Hook", mcp: "MCP server", plugin: "Plugin",
};
export type Scalar =
  | { kind: "claude"; layer: EditableLayer; key: SettingKey; desired: "on" | "off" | "unset" }
  | { kind: "codex"; key: CodexField; value: CodexValue }
  | { kind: "hooks"; enabled: boolean };
export type Resource = { kind: "resource"; family: Family; revision: string; agents: string[] };
export type Spec = Scalar | Resource;
export type Item = { slot: string; requires: string[]; spec: Spec };
export type Origin = { kind: "team" | "community"; collection: string; release: number; previous: string | null };
export type Manifest = { schema: 1; name: string; origin: Origin | null; items: Item[] };
export type Version = { profile: string; revision: string };
export type Saved = { version: Version; number: number; savedAt: number };
export type Summary = Saved & { name: string; origin: Origin | null; items: number; assigned: string | null };
export type Candidate = Omit<Resource, "kind"> & {
  reference: string; path: string; layer: Layer; executable: boolean; missing: number; unverified: number;
};
export type Catalog = {
  observedAt: number; candidates: Candidate[]; claude: SettingsReport; codex: CodexReport; gaps: number;
};
export type Library = { profiles: Summary[]; catalog: Catalog };
export type Draft = { document: string; base: Version | null };
export type Difference = { slot: string; before: Item | null; after: Item | null };
export type Review = {
  token: string; revision: string; manifest: Manifest; document: string; differences: Difference[]; previousName: string | null;
};

export type Decision =
  | { mode: "keep" | "skip" | "replace" }
  | { mode: "map"; reference: string; revision: string }
  | { mode: "override"; spec: Scalar };
export type Choice = { target: string; slot: string; decision: Decision };
export type Selection = { version: Version; targets: string[]; choices: Choice[] };
export type Assignment = {
  stamp: string; savedAt: number; selection: Selection; rollback: { prior: Selection | null; set: string | null } | null;
};
export type Run = {
  action: "assigned" | "applied" | "failed" | "reverted" | "checked"; recordedAt: number;
  version: Version; differences: number; blocked: number; set: string | null;
};
export type Detail = {
  version: Version; manifest: Manifest; document: string; history: Saved[]; comparison: Difference[] | null;
  compared: Pick<Manifest, "name" | "origin"> | null;
  assignment: Assignment | null; runs: Run[];
};
export type Row = {
  target: string; slot: string; path: string | null; desired: string; actual: string | null;
  reference: string | null; dependencies: string[]; consumers: string[];
  state: "matched" | "add" | "change" | "remove" | "missing" | "conflict" | "unsupported" | "mapped" | "kept" | "skipped";
  notes: string[]; blocked: boolean; selected: boolean;
};
export type Plan = {
  selection: Selection; token: string; rows: Row[]; blocked: number; assigned: boolean; gaps: number; changes: BatchPreview | null;
};
export type Revert = { token: string; prior: Selection | null; changes: BatchPreview | null };
export type ResultRecord = { assignment: Assignment | null; files: ChangeSet | null };
export type Operation =
  | { action: "assign"; selection: Selection; apply: boolean; token: string }
  | { action: "undo"; profile: string; token: string }
  | { action: "check"; selection: Selection; token: string }
  | { action: "delete"; version: Version }
  | { action: "detach"; profile: string; stamp: string };
export type Result = ResultRecord | Run | { deleted: true } | { detached: true };
