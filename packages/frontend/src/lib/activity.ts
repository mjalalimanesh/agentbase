import type { Comparison, Inventory } from "@/lib/agentbase";

export type Runtime = "codex" | "claude-code";
export type State = "running" | "waiting" | "idle" | "completed" | "failed" | "unknown";
export type Outcome = "succeeded" | "failed" | "denied" | "unknown";
export type EventKind = "started" | "turnStarted" | "toolStarted" | "toolResult" | "fileChange" |
  "error" | "idle" | "waiting" | "permissionRequest" | "ended" | "gap" | "disconnected";
export type Tool = "shell" | "read" | "write" | "search" | "network" | "mcp" | "agent" | "other";
export type Command = "build" | "test" | "check" | "install" | "versionControl" | "inspect" | "transfer" |
  "remove" | "permissions" | "interpreter" | "other";
export type Indicator = "sensitivePath" | "credentialPattern" | "privilegeRequest" |
  "recursiveRemoval" | "outboundOption" | "policyFile";
export const commandLabel: Record<Command, string> = {
  build: "Build", test: "Test", check: "Check", install: "Install", versionControl: "Version control",
  inspect: "Inspect", transfer: "Transfer", remove: "Remove", permissions: "Permissions",
  interpreter: "Interpreter", other: "Unclassified",
};
export interface Session {
  id: string;
  runtime: Runtime;
  parentId: string | null;
  workspace: Inventory["workspace"];
}

export type ActivitySource = "claudeStreamJson" | "codexJson" | "claudeHook";
export const sourceName: Record<ActivitySource, string> = {
  claudeStreamJson: "Claude stream JSON", codexJson: "Codex JSON", claudeHook: "Claude Code hook",
};
export interface SessionState {
  session: Session;
  source: ActivitySource;
  hasStart: boolean;
  origin: null | {
    worktreeId: string | null;
    checkoutId?: string;
    branch: string | null;
    process: null | { id: string; environment: string };
  };
  status: State;
  lastAt: number;
  events: number;
  gaps: number;
  failedTools: number;
  errors: number;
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
    source: ActivitySource;
    sourceId: string;
    sequence: number;
    receivedAt: number;
    sourceAt: number | null;
    kind: EventKind;
    outcome: Outcome;
    evidence: string;
    tool: Tool | null;
    context?: { command: Command | null; indicators: Indicator[] };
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
  consent: { enabled: boolean; connections: boolean };
  sessions: SessionState[];
  entries: ActivityEntry[];
}

export interface InvestigationStep {
  sequence: number;
  receivedAt: number;
  evidence: string;
  kind: EventKind;
  outcome: Outcome;
  tool: Tool | null;
  exitCode: number | null;
  command: Command | null;
  invocationStart: string | null;
  snapshotId: number | null;
  snapshotAt: number | null;
}
export interface Run {
  id: string;
  runtime: Runtime;
  status: State;
  gaps: number;
  failedTools: number;
  errors: number;
  steps: InvestigationStep[];
  focusIndex: number;
  snapshots: number;
  parent: string | null;
  children: string[];
  unresolvedParent: boolean;
}
export type WorktreeBaseline = { id: string; runtime: Runtime; lastAt: number; gaps: number };
export interface Investigation {
  worktrees?: { subject: string; baseline: string; baselineProject: string };
  version: 1;
  observedAt: number;
  subject: Run;
  lead: "denied" | "nonZeroExit" | "failedTool" | "failedRun" | "error";
  baseline: Run | null;
  alignment: "sameCategory" | "sameTool" | "endOnly" | null;
  comparison: Comparison | null;
  summary: string;
}

export type ActivityGroup = "recent" | "running" | "attention";
export interface OverviewSession extends SessionState {
  groups: ActivityGroup[];
  action: null | Pick<ActivityEntry["event"], "sequence" | "receivedAt" | "evidence" | "kind" |
    "tool" | "outcome" | "exitCode"> & { command: Command | null; commandSource: string | null };
}

export type ActivityOverview = { enabled: false } | {
  enabled: true;
  observedAt: number;
  excluded: number;
  projects: Array<{
    id: string;
    name: string;
    activity: null | { enabled: boolean; total: number; running: number; attention: number; sessions: OverviewSession[] };
  }>;
};

export const runtimeName: Record<Runtime, string> = { "claude-code": "Claude Code", codex: "Codex" };
export const kindName: Record<EventKind, string> = {
  started: "Session started", turnStarted: "Turn started", toolStarted: "Tool call", toolResult: "Tool result",
  fileChange: "File change", error: "Runtime error", waiting: "Waiting", idle: "Idle", ended: "Run ended",
  permissionRequest: "Permission requested", gap: "Evidence gap", disconnected: "Stream ended early",
};
export const timeText = (t: number) => new Date(t).toLocaleString(undefined, { dateStyle: "short", timeStyle: "medium" });
