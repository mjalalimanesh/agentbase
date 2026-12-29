import type { CodexField, CodexReport, CodexValue, Layer, SettingKey, SettingsReport } from "@/lib/agentbase";

export type HealthCheck = "credential" | "cleartext" | "malformedServer" | "overlappingName"
  | "missingDependency" | "unreadableDependency" | "permissionConflict" | "wideAllow"
  | "unrestrictedSandbox" | "mixedModels" | "duplicateSkill" | "brokenLink" | "possibleInstructionConflict";
type Runtime = "codex" | "claude-code";
export interface Finding {
  check: HealthCheck;
  severity: "high" | "medium" | "low";
  hypothesis: boolean;
  runtime: Runtime | null;
  layer: Layer;
  family: "skills" | "hooks" | "mcp" | "settings" | "instructions";
  source: string;
  reference: string;
  revision: string | null;
  related: string | null;
}
type Auth = "environment" | "header" | "embedded" | "oAuthHint";
interface Source {
  runtime: Runtime;
  layer: Layer;
  status: SettingsReport["sources"][number]["status"];
  path: string;
}
export interface Server {
  id: string;
  position: number;
  revision: string;
  disabled: boolean;
  invalid: boolean;
  credential: boolean;
  overlapping: boolean;
  transport: "tls" | "stdio" | "loopback" | "cleartext" | "unknown";
  authentication: Auth[];
  allowedTools: number | null;
  deniedTools: number | null;
  dependency: "present" | "missing" | "unreadable" | null;
}
export interface Health {
  observedAt: number;
  claude: SettingsReport;
  codex: CodexReport;
  hooks: (Source & { handlers: number; commands: number; gaps: number })[];
  mcp: (Source & { servers: Server[]; truncated: boolean })[];
  incomplete: boolean;
  truncated: boolean;
  findings: Finding[];
}
export interface Fact {
  runtime: Runtime;
  layer: Layer;
  revision: string;
  detail:
    | { kind: "file" | "instruction" }
    | { kind: "claude"; key: SettingKey; value: boolean }
    | { kind: "codex"; key: CodexField; value: CodexValue }
    | { kind: "hook"; trigger: string; handler: string; script: string | null }
    | { kind: "mcp"; disabled: boolean }
    | { kind: "writableRoots"; count: number };
}
export interface ConfigurationChange {
  id: string;
  before: Fact | null;
  after: Fact | null;
  executable: boolean;
  reviewExpansion: boolean;
}

export function factName(detail: Fact["detail"]) {
  switch (detail.kind) {
    case "file": return "Settings file";
    case "instruction": return "Instruction file";
    case "claude":
    case "codex": return detail.key;
    case "hook": return detail.trigger + " · " + detail.handler + " hook";
    case "mcp": return "MCP declaration";
    case "writableRoots": return "Additional writable roots";
  }
}

export function factValue(fact: Fact | null) {
  if (!fact) return "Not observed";
  const d = fact.detail;
  switch (d.kind) {
    case "claude":
    case "codex": return String(d.value);
    case "mcp": return (d.disabled ? "Disabled · " : "") + fact.revision.slice(0, 10);
    case "writableRoots": return d.count + " listed · " + fact.revision.slice(0, 10);
    case "hook": return fact.revision.slice(0, 10) + (d.script ? " · script " + d.script.slice(0, 10) : "");
    default: return fact.revision.slice(0, 10);
  }
}

export const runtimeName = { codex: "Codex", "claude-code": "Claude Code" };
export const authName = { environment: "Environment reference", header: "Auth header", embedded: "Inline value", oAuthHint: "OAuth hint" };
