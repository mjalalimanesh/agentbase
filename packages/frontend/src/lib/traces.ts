// Transport types correspond to the Rust v1 projection. No native span bodies.
import type { Tool } from "@/lib/activity";

export type Format = "agentbase" | "agentsSdk" | "langSmith" | "otlp";
export type Role = "agent" | "workflow" | "model" | "tool" | "handoff" | "message" | "check" | "other";
export type Outcome = "open" | "finished" | "succeeded" | "failed" | "interrupted" | "unknown";
export type Kind = "parent" | "delegation" | "handoff" | "dependency" | "retry" | "message" | "reference";
export type Severity = "low" | "medium" | "high";
export type Measured = number | null;

export interface Span {
  id: string;
  sourceTrace: string;
  format: Format;
  parent: string | null;
  role: Role;
  stage: string | null;
  runtime: string | null;
  startMs: Measured;
  endMs: Measured;
  outcome: Outcome;
  gaps: string[];
  task: string | null;
  attempt: Measured;
  attemptId: string | null;
  tool: Tool | null;
  operation: string | null;
  call: string | null;
  grants: string[] | null;
  used: string[] | null;
  lastProgressMs: Measured;
  budgetMs: Measured;
  measurements: {
    id: string;
    scope: "direct" | "inclusive";
    values: { tokens: Measured; cpuMs: Measured; costMicrosUsd: Measured };
  }[];
}
export interface Link {
  id: string;
  kind: Kind;
  basis: "native" | "instrumented" | "proposed";
  from: string;
  to: string | null;
  via: string | null;
  expectedGrants: string[] | null;
  planned: boolean;
  waitMs: Measured;
}
export interface Relationship {
  link: Link;
  state: "recorded" | "inferred" | "unresolved";
  reason: string | null;
  timingMismatch: boolean;
}
export interface Graph {
  version: 1;
  observedThroughMs: Measured;
  id: string;
  spans: Span[];
  relationships: Relationship[];
  workLinks: string[];
  findings: { id: string; source: string; span: string; signal: string; severity: Severity; atMs: Measured }[];
  gaps: { span: string; reason: string }[];
}
export interface Total {
  value: Measured;
  contributors: string[];
  suppressed: number;
  conflicts: number;
  partial: boolean;
}
export interface Pattern {
  kind: "possibleStall" | "repeatedFailure" | "repeatedTool" | "dependencyWait";
  spans: string[];
  link: string | null;
  durationMs: Measured;
}
export interface Analysis {
  timing: {
    startMs: Measured; endMs: Measured; elapsedMs: Measured; coveredMs: Measured; summedWorkMs: Measured;
    partial: boolean;
    spans: { span: string; durationMs: Measured; selfMs: Measured; repeatedCall: boolean }[];
    uncovered: { after: string; before: string; startMs: number; endMs: number }[];
  };
  tools: { total: number; byTool: Partial<Record<Tool, number>>; repeatedIds: number; partial: boolean };
  charges: { tokens: Total; cpuMs: Total; costMicrosUsd: Total };
  patterns: Pattern[];
}

export interface Transfer {
  link: string;
  parent: string;
  child: string;
  expanded: string[] | null;
  unexpected: string[] | null;
  exercised: string[] | null;
  outsideGrant: string[] | null;
  severity: Severity | null;
  risks: string[];
}
export interface Incident {
  id: string;
  severity: Severity;
  anchors: string[];
  transfers: string[];
  findings: string[];
  downstream: string[];
  paths: string[];
  partial: boolean;
}
export interface Report {
  graph: Graph;
  analysis: Analysis;
  security: { transfers: Transfer[]; incidents: Incident[]; unresolvedFindings: string[] };
  audit: string;
}
export interface Summary {
  id: string;
  revision: string;
  firstAt: number;
  updatedAt: number;
  expiresAt: number;
  keepDays: number;
  spans: number;
  sources: Format[];
  gaps: number;
  incidents: number;
  failures: number;
}
export interface Index { version: 1; project: string; capacity: number; records: Summary[] }
export interface Batch { project: string; document: string; keepDays: number; reviewSensitive: true }
export interface Preview {
  change: "create" | "extend" | "replay";
  review: string;
  keepDays: number;
  expiresAt: number | null;
  addedSpans: number;
  updatedSpans: number;
  addedLinks: number;
  addedFindings: number;
  report: Report;
}
export interface Detail { summary: Summary; report: Report }
