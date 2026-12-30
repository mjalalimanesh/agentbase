import { layerName, type CodexField, type Rule } from "@/lib/agentbase";
import { authName, type Coverage, type Health, type Runtime } from "@/lib/health";

export type AccessCell = {
  lines: string[];
  coverage: Coverage;
  unknown: boolean;
  link: string;
  action: string;
};

function plural(n: number, singular: string) {
  return n + " " + singular + (n === 1 ? "" : "s");
}

export const capabilities = ["Filesystem", "Network", "Shell approvals", "Tools and auth", "Hooks"] as const;
export type Capability = (typeof capabilities)[number];

export function accessCells(id: string, report: Health, runtime: Runtime): Record<Capability, AccessCell> {
  const { hooks, mcp, rules, settings } = report.access[runtime];
  const project = "/projects/" + encodeURIComponent(id) + "?view=";
  const claude = runtime === "claude-code";
  const count = (tool: Rule["tool"]) => {
    const list = rules[tool];
    return (["deny", "ask", "allow"] as const).flatMap(key => list?.[key] ? [list[key] + " " + key] : [])
      .join(" · ") || "Unknown";
  };
  const resolution = (key: CodexField) => report.codex.resolutions.find(f => f.key === key);
  const field = (key: CodexField) => {
    const option = resolution(key);
    if (!option?.value || !option.winner) return "Unknown";
    return option.value + " (" + layerName[option.winner].toLowerCase() + ")";
  };
  const setting = (lines: string[], ...fields: CodexField[]): AccessCell => ({
    lines,
    coverage: { ...settings, partial: settings.partial || (!claude && fields.some(k => resolution(k)?.incomplete)) },
    unknown: lines.some(text => text.includes("Unknown")),
    action: "View settings",
    link: project + "settings&runtime=" + runtime,
  });
  const lists = (n: number, entries: number) => n > 0 ? entries + " across " + plural(n, "list") : "Unknown";
  const tools = [
    mcp.coverage.layers.length ? plural(mcp.declarations, "MCP declaration") : "No parsed MCP source",
    ...(mcp.disabled ? [mcp.disabled + " disabled"] : []),
    ...(mcp.overlapping ? [mcp.overlapping + " with overlapping names"] : []),
    ...(claude ? ["MCP rules · " + count("mcp")] :
      mcp.allowedLists || mcp.deniedLists ? [
        "Allow · " + lists(mcp.allowedLists, mcp.allowedEntries),
        "Deny · " + lists(mcp.deniedLists, mcp.deniedEntries),
      ] : []),
    "Auth · " + (mcp.authentication.map(k => authName[k]).join(", ") || "Unknown"),
  ];
  const disabled = report.claude.resolutions.find(r => r.key === "disableAllHooks");
  const feature = claude ? "Disable all · " + (disabled?.value ?? "Unknown") : "Feature · " + field("features.hooks");
  const profile = resolution("default_permissions")?.value;
  return {
    Filesystem: setting(claude ? ["Read · " + count("read"), "Write · " + count("edit")]
      : [profile ? "Profile · " + field("default_permissions") : field("sandbox_mode")], "sandbox_mode", "default_permissions"),
    Network: setting(claude ? [count("network")] : ["Workspace · " + field("sandbox_workspace_write.network_access"),
      "Search · " + field("web_search")], "sandbox_workspace_write.network_access", "web_search"),
    "Shell approvals": setting([claude ? count("shell") : field("approval_policy")], "approval_policy"),
    "Tools and auth": {
      lines: tools,
      coverage: { ...mcp.coverage, partial: mcp.coverage.partial || (claude && settings.partial) },
      unknown: !mcp.coverage.layers.length,
      action: "Inspect sources",
      link: project + "health#mcp-declarations",
    },
    Hooks: {
      lines: [hooks.coverage.layers.length ? plural(hooks.declarations, "handler") + " · " +
        plural(hooks.commands, "command") : "No parsed hook source", feature],
      coverage: { ...hooks.coverage, partial: hooks.coverage.partial ||
        Boolean(claude ? disabled?.incomplete : resolution("features.hooks")?.incomplete) },
      unknown: !hooks.coverage.layers.length,
      action: "Inspect hooks",
      link: project + "hooks",
    },
  };
}
