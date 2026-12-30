import type { ActivityEntry, Command, EventKind, Indicator, Outcome, Runtime, Tool } from "@/lib/activity";
import type { Inventory } from "@/lib/agentbase";
import type { Finding } from "@/lib/health";

export type Rule = "configuration" | "accessExpansion" | "hookChange" | "sensitiveFile" | "credentialInput" | "privilegeRequest" |
  "permissionChange" | "recursiveRemoval" | "policyWrite" | "unrestrictedCommand" | "mcpConcern" |
  "possibleInjection" | "possibleBypass" | "possibleExposure" | "denied" | "waiting" | "interrupted" |
  "failure" | "completed";
export type NoticeResponse = { enabled: false } | { enabled: true; keys: string[] };
export type DesktopAlerts = { mode: "on"; baseline: string[] } |
  { mode: "off" | "requesting" | "blocked" | "unavailable" | "failed" };
export type Category = "security" | "failure" | "blocked" | "milestone";
export type Severity = Finding["severity"];
export type State = "open" | "investigating" | "acknowledged" | "exception";
export type Decision = { mode: "open" | "investigate" | "acknowledge" } |
  { mode: "except"; duration: "hour" | "day" | "week" };
export interface Preferences {
  enabled: boolean;
  minimum: Severity;
  security: boolean;
  experimental: boolean;
  failures: boolean;
  blocked: boolean;
  milestones: boolean;
  quiet: { start: number; end: number } | null;
}
export type Change =
  | { action: "review"; id: string; stamp: string; decision: Decision }
  | { action: "preferences"; stamp: string; preferences: Preferences }
  | { action: "reset"; stamp: string };
export interface Citation {
  id: number;
  sequence: number;
  evidence: string;
  receivedAt: number;
  source: ActivityEntry["event"]["source"];
  kind: EventKind;
  outcome: Outcome;
  tool: Tool | null;
  command: Command | null;
  indicators: Indicator[];
  snapshotId: number | null;
  snapshotAt: number | null;
  conflict: boolean;
}
export interface Brief {
  kind?: EventKind | null; tool: Tool | null; experimental: boolean;
  id: string; category: Category; rule: Rule; runtime: Runtime | null; severity: Severity; count: number; latestAt: number;
}
export interface Group extends Brief {
  stamp: string;
  confidence: "low" | "medium" | "high";
  session: string | null;
  snapshotId: number | null;
  issue: Omit<Finding, "source"> | null;
  history: null | { kind: "permission" | "executableHook"; runtime: Runtime; before: number; after: number;
    beforeAt: number; afterAt: number; partial: boolean; count: number; references: string[] };
  firstAt: number;
  examples: { event: Citation; related: Citation | null; result: Citation | null }[];
  review: { state: State; updatedAt: number | null; expiresAt: number | null };
  notify: boolean;
}
export interface Summary {
  total: number; open: number; high: number; security: number; failed: number; blocked: number;
  milestones: number; notifications: number; omitted: number;
}
export interface Report {
  workspace: Inventory["workspace"];
  observedAt: number;
  enabled: boolean;
  checkedAt: number | null;
  incomplete: boolean;
  missingSnapshots: number;
  incompleteSnapshots: number;
  historyCoverage: { compared: number; partial: number; unavailable: number };
  gaps: number;
  groups: Group[];
  summary: Summary;
  preferences: Preferences;
  preferenceStamp: string;
}

export type Overview = { enabled: false } | {
  enabled: true;
  observedAt: number;
  excluded: number;
  projects: { id: string; name: string; inbox: null | {
    summary: Summary; incomplete: boolean; recent: Brief[]; notifications: string[];
  }}[];
};
export const categories: Record<Category, string> = {
  security: "Security", blocked: "Blocked", failure: "Failures", milestone: "Milestones",
};
export const states: Record<State, string> = {
  open: "Open", investigating: "Investigating", acknowledged: "Acknowledged", exception: "Exception",
};
export const severity = { high: "danger", medium: "warning", low: "default" } as const;
