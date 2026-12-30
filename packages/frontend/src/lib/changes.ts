import type { HookSource, CodexField, CodexValue, EditableLayer, EditDelta, SettingKey } from "@/lib/agentbase";

export type Destination = "shared" | "local" | "codex";
export const filePath: Record<Destination, string> = {
  shared: ".claude/settings.json", local: ".claude/settings.local.json", codex: ".codex/config.toml",
};

export type FileEdit =
  | { kind: "set"; layer: EditableLayer; key: SettingKey; value: boolean }
  | { kind: "unset"; layer: EditableLayer; key: SettingKey }
  | { kind: "codex"; key: CodexField; value: CodexValue };

export type BatchRequest = { action: "update"; changes: FileEdit[] } | { action: "restore"; id: string };
export interface FileChange {
  destination: Destination;
  before: string;
  after: string;
  changes: EditDelta[];
  selective: boolean;
}
export interface BatchPreview {
  token: string;
  files: FileChange[];
  enabling: HookSource[];
  inlineHooks: boolean;
  skipped: { destination: Destination; reason: "unchanged" | "alreadyPrior" | "untouched" | "diverged" | "unavailable" }[];
}
export interface ChangeSet {
  id: string;
  createdAt: number;
  outcome: "unfinished" | "applied" | "rolledBack" | "attention";
  reverts: string | null;
  profile: string | null;
  files: Array<FileChange & {
    progress: "untouched" | "installing" | "installed" | "restoring" | "restored";
    current: "prior" | "applied" | "changed" | "unavailable";
  }>;
}
export interface ChangeHistory {
  records: ChangeSet[];
  unreadable: number;
}
