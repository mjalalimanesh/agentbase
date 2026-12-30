import type { CodexField, CodexReport, CodexValue, Layer, Rule, SettingKey, SettingsReport } from "@/lib/agentbase";

export type HealthCheck = "credential" | "cleartext" | "malformedServer" | "overlappingName"
  | "missingDependency" | "unreadableDependency" | "permissionConflict" | "wideAllow"
  | "unrestrictedSandbox" | "mixedModels" | "duplicateSkill" | "brokenLink" | "possibleInstructionConflict";
export type Runtime = "codex" | "claude-code";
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
export type Coverage = { layers: Layer[]; partial: boolean };
export interface AccessSummary {
  settings: Coverage;
  rules: Partial<Record<Rule["tool"], Partial<Record<Rule["policy"], number>>>>;
  hooks: { coverage: Coverage; declarations: number; commands: number };
  mcp: {
    coverage: Coverage;
    declarations: number;
    disabled: number;
    overlapping: number;
    authentication: Auth[];
    allowedLists: number;
    deniedLists: number;
    allowedEntries: number;
    deniedEntries: number;
  };
}
export interface Health {
  observedAt: number;
  claude: SettingsReport;
  codex: CodexReport;
  access: Record<Runtime, AccessSummary>;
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

export const guidance: Record<HealthCheck, [string, string]> = {
  credential: ["Possible inline credential", "A value resembles a credential. Inspect it locally. If it is real, check who could read it, rotate it if exposed and use an environment reference where supported."],
  cleartext: ["Unencrypted remote MCP address", "A non-loopback address uses HTTP or WS. Data could travel without transport encryption. Verify the endpoint and use a protected transport."],
  malformedServer: ["Unsupported MCP declaration", "The transport or options could not be interpreted reliably. Check the server type, command and URL in the source."],
  overlappingName: ["MCP name in several layers", "Compare the declarations in each scope. Trust settings and runtime precedence may determine which one loads."],
  missingDependency: ["Script missing at project root", "Check the script path and runtime working directory. A file elsewhere may still resolve at launch."],
  unreadableDependency: ["Cannot verify script", "The target may be inaccessible, linked or too large. Check it locally before enabling the declaration."],
  permissionConflict: ["Competing permission rules", "The same rule text has multiple policies. Compare the matching layers and review any managed restrictions."],
  wideAllow: ["Broad allow rule", "The rule has no recognized restriction or uses a broad wildcard. Check whether a narrower tool pattern is sufficient."],
  unrestrictedSandbox: ["Full access declared", "Review the file layer that requests full access. Managed policy or a launch option can change the actual sandbox."],
  mixedModels: ["Multiple permission models", "A permission profile and legacy sandbox options were both found. Resolve the overlap before relying on either."],
  duplicateSkill: ["Duplicate skill content", "Two distinct skill files have identical bytes. Compare both sets of consumers before consolidating them."],
  brokenLink: ["Broken skill reference", "A link could not resolve. Check scan gaps in Skill sources for the affected path."],
  possibleInstructionConflict: ["Possible instruction conflict", "Opposing always and never lines share the same wording. Review their context and scope. One source may override the other."],
};
