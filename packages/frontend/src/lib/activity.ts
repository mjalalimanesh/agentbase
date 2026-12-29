import type { Inventory } from "@/lib/agentbase";

export type Runtime = "codex" | "claude-code";
export type State = "running" | "waiting" | "idle" | "completed" | "failed" | "unknown";
export type Outcome = "succeeded" | "failed" | "denied" | "unknown";
export type EventKind = "started" | "turnStarted" | "toolStarted" | "toolResult" | "fileChange" |
  "error" | "idle" | "waiting" | "ended" | "gap" | "disconnected";
export type Tool = "shell" | "read" | "write" | "search" | "network" | "mcp" | "agent" | "other";
export interface Session {
  id: string;
  runtime: Runtime;
  parentId: string | null;
  workspace: Inventory["workspace"];
}

export interface SessionState {
  session: Session;
  status: State;
  lastAt: number;
  events: number;
  gaps: number;
  failedTools: number;
  stale: boolean;
  disconnected: boolean;
  conflict: boolean;
}

export interface ActivityEntry {
  id: number;
  snapshotId: number | null;
  snapshotAt: number | null;
  conflict: boolean;
  event: {
    version: 1;
    session: Session;
    source: "claudeStreamJson" | "codexJson";
    sourceId: string;
    sequence: number;
    receivedAt: number;
    sourceAt: number | null;
    kind: EventKind;
    outcome: Outcome;
    evidence: string;
    tool: Tool | null;
    invocationId: string | null;
    exitCode: number | null;
    durationMs: number | null;
    usage: null | {
      inputTokens: number | null; outputTokens: number | null;
      cachedTokens: number | null; costMicrosUsd: number | null;
    };
  };
}

export interface Activity {
  observedAt: number;
  consent: { enabled: boolean };
  sessions: SessionState[];
  entries: ActivityEntry[];
}

export type ActivityOverview = { enabled: false } | {
  enabled: true;
  observedAt: number;
  excluded: number;
  projects: Array<{
    id: string;
    name: string;
    activity: null | { enabled: boolean; total: number; running: number; attention: number; sessions: SessionState[] };
  }>;
};

export const runtimeName: Record<Runtime, string> = { "claude-code": "Claude Code", codex: "Codex" };
export const kindName: Record<EventKind, string> = {
  started: "Session started", turnStarted: "Turn started", toolStarted: "Tool call", toolResult: "Tool result",
  fileChange: "File change", error: "Runtime error", waiting: "Waiting", idle: "Idle", ended: "Run ended",
  gap: "Evidence gap", disconnected: "Stream ended early",
};
export const needsAttention = (s: SessionState) =>
  s.failedTools > 0 || s.gaps > 0 || ["waiting", "failed", "unknown"].includes(s.status);
export const timeText = (t: number) => new Date(t).toLocaleString(undefined, { dateStyle: "short", timeStyle: "medium" });
