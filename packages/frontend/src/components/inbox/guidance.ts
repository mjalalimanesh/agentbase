import type { Brief, Group, Rule } from "@/lib/inbox";
import { guidance } from "@/lib/health";

export const titles: Record<Rule, string> = {
  configuration: "Configuration finding",
  accessExpansion: "Possible access expansion",
  hookChange: "Executable hook changed",
  sensitiveFile: "Sensitive path in a tool request",
  credentialInput: "Possible credential in command input",
  privilegeRequest: "Elevated privileges requested",
  permissionChange: "File permission command",
  recursiveRemoval: "Recursive removal requested",
  policyWrite: "Policy or instruction write requested",
  unrestrictedCommand: "Shell activity with a broad grant on file",
  mcpConcern: "MCP activity with a configuration concern",
  possibleInjection: "Possible instruction injection",
  possibleBypass: "Possible permission bypass",
  possibleExposure: "Possible data exposure",
  denied: "Action denied",
  waiting: "Waiting for input",
  interrupted: "Session status unknown",
  failure: "Failure reported",
  completed: "Run completed",
};

type Advice = [impact: string, limits: string, response: string];
const advice: Record<Exclude<Rule, "configuration">, Advice> = {
  accessExpansion: [
    "Two saved snapshots differ on declarations that can allow broader access.",
    "The observations cover selected project declarations. Inherited policy, runtime use and the author of the change are unknown.",
    "Compare the snapshots. Verify each highlighted rule or setting against the access this project needs.",
  ],
  hookChange: [
    "A command, HTTP or MCP hook was added or changed, or a linked script revision changed.",
    "A changed declaration or script cannot establish activation, execution or who made the change.",
    "Compare the snapshots and review the current handler and its dependencies before the next run.",
  ],
  sensitiveFile: [
    "The tool referenced a path associated with credentials or private settings.",
    "A path in a request cannot establish what was read, modified or disclosed.",
    "Check the tool outcome and whether this task needed access to that file.",
  ],
  credentialInput: [
    "A value resembled a credential in command text. Someone with access to process details or shell history may see it.",
    "Placeholders can match. The original value was discarded.",
    "Inspect the source locally. If a real secret was exposed, follow the owner’s rotation procedure.",
  ],
  privilegeRequest: [
    "The shell input requests elevated privileges, which could extend the effect of the command beyond the project.",
    "The request alone cannot show whether elevation was granted.",
    "Check the approval and outcome. Confirm that the task required the additional privileges.",
  ],
  permissionChange: [
    "The input resembles a change to file permissions or ownership.",
    "The flags, target and resulting permissions are unknown.",
    "Review the affected file and compare current permissions to the intended scope.",
  ],
  recursiveRemoval: [
    "A removal command requested recursion. A single request can affect an entire directory.",
    "Routine cleanup can also match. Actual deletions and recovery options are unknown.",
    "Check the target and outcome in the originating tool. Review local changes before restoring files.",
  ],
  policyWrite: [
    "The request targets settings, instructions or a tool declaration that can affect future sessions.",
    "The match is based on a filename. A failed attempt may leave the file unchanged.",
    "Review the change and compare saved snapshots. Check which agents might read this file.",
  ],
  unrestrictedCommand: [
    "The linked project snapshot recorded full sandbox access or a broad shell allow rule.",
    "Launch flags, trust and managed restrictions are unknown. The snapshot cannot prove that this command used the grant.",
    "Compare the recorded declaration to the expected scope, then inspect the invocation and result.",
  ],
  mcpConcern: [
    "The linked snapshot included an enabled MCP declaration with a possible credential or unencrypted address.",
    "The tool category identifies no particular server. The invocation could have used a different declaration.",
    "Check the server chosen in the originating runtime and compare its transport and authentication with the saved revision.",
  ],
  possibleInjection: [
    "A reported successful policy or instruction write preceded a sensitive action within eight sequence positions.",
    "These actions may be independent. No instruction text, loading decision or causal link is available.",
    "Compare instruction revisions and verify the intent of the later tool request.",
  ],
  possibleBypass: [
    "An explicit denial preceded success for a different call in the same tool category within eight sequence positions.",
    "An approved retry or unrelated action can look identical. Request equality and approvals are unknown.",
    "Review the original denial, later request and approval history separately.",
  ],
  possibleExposure: [
    "A transfer option appeared alongside a sensitive path or credential indicator, or shortly after a sensitive inspection.",
    "Destination, transferred bytes and their source are unknown. Adjacent actions can be unrelated.",
    "Check the originating tool’s result and the intended source and destination before treating this as disclosure.",
  ],
  denied: [
    "The source marked a tool action as denied. The task may be waiting for a decision or another approach.",
    "The reason is unavailable. Other work in the same session may have continued.",
    "Review the failed step and task requirements before changing permissions.",
  ],
  waiting: [
    "The last supported observation indicates a wait.",
    "Only connected sources can report a later decision.",
    "Check the originating terminal for an outstanding request.",
  ],
  interrupted: [
    "A stream stopped reporting or its observations are incomplete or conflicting.",
    "The session may still be running. Silence cannot establish an outcome.",
    "Check the originating terminal and inspect gaps in the timeline.",
  ],
  failure: [
    "The runtime reported a failed step or run.",
    "A failed step can be followed by a successful retry. The full task outcome depends on later evidence.",
    "Open the investigation and compare the failed step with a completed baseline.",
  ],
  completed: [
    "The runtime reported a successful end to this run.",
    "A terminal success can coexist with earlier failed actions.",
    "Review the timeline and verify the requested result in the project.",
  ],
};
export function briefTitle(group: Brief) {
  if (group.rule === "waiting" && group.kind === "permissionRequest") return "Permission requested" + (group.tool ? " · " + group.tool : "");
  if (group.rule !== "failure") return titles[group.rule];
  if (group.kind === "ended") return "Run failed";
  if (group.kind === "error") return "Runtime error";
  return group.tool ? "Tool failed · " + group.tool : "Tool failed";
}

export function describe(group: Group) {
  if (group.rule === "waiting" && group.examples.at(-1)?.event.kind === "permissionRequest") {
    return {
      title: briefTitle({ ...group, kind: "permissionRequest" }),
      impact: "The provider requested permission for a tool. A decision may be pending.",
      limits: "The request has no call ID. Approval, denial and execution are unknown.",
      response: "Review the request in the originating runtime. AgentBase cannot respond to it.",
    };
  }
  if (group.rule === "configuration" && group.issue) {
    const [title, response] = guidance[group.issue.check];
    return { title, response, impact: "The current file scan found a declaration that needs review.",
      limits: "This finding describes files on disk. Runtime loading and use are unknown." };
  }
  const [impact, limits, response] = group.rule === "configuration" ?
    ["Configuration evidence is incomplete.", "Use is unknown.", "Refresh the configuration scan."] : advice[group.rule];
  return { title: briefTitle({ ...group, kind: group.examples.at(-1)?.event.kind }), impact, limits, response };
}
