import type { McpServer } from "@/lib/types";

export function mcpTarget(server: McpServer) {
  if (server.transport !== "stdio") return server.origin ?? "Unknown endpoint";
  const count = server.arguments;
  return (server.launcher ?? "Unknown command") + " · " + count + " hidden argument" + (count === 1 ? "" : "s");
}
