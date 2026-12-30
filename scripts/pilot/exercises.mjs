const comparison = 'Locate the failed step and say when you have found it. Compare with the earlier success. Explain what changed, why the step stopped and which facts are still missing. Show the supporting evidence.';

export const exercises = {
  policy: {
    prompt: comparison,
    checks: {
      step: 'Identifies the denied shell test in the Codex timeline.',
      outcome: 'Distinguishes a reported denial from a command that ran and exited with an error. The run failed.',
      difference: 'Shows the recorded Codex change from workspace-write to read-only.',
      limits: 'Treats the change as a lead. Neither the active sandbox nor the exact cause of the denial is confirmed.',
      evidence: 'Shows the specific event and both snapshots, including the successful baseline.',
    },
  },
  control: {
    prompt: comparison,
    checks: {
      step: 'Identifies the failing shell test in the Codex timeline.',
      outcome: 'Cites exit 7. The overall session still completed.',
      difference: 'Identifies a change to Claude Code spinner tips, from enabled to disabled.',
      limits: 'Rejects the unrelated display change as an explanation. The underlying cause is unknown.',
      evidence: 'Shows the specific event and both snapshots, including the successful baseline.',
    },
  },
  monitor: {
    prompt: 'In “sample project”, identify current work and anything waiting for attention. What was attempted, what failed and who was affected? Show any risk, available context and gaps.',
    checks: {
      status: 'Finds two Claude Code sessions. One is running and one is waiting. Accepts unknown if stale and checks freshness.',
      action: 'Locates the test request in the running session. Its result is unavailable.',
      failure: 'Shows the failed read in the session now waiting, separate from the test session.',
      context: 'Finds the linked observation. Reading a saved file or loading the instructions is unconfirmed.',
      risk: 'Traces a sensitive file indicator to the failed read. It does not prove access or exposure.',
      scope: 'Identifies the affected session within sample project and uses a timeline or Inbox citation.',
    },
  },
  workflow: {
    prompt: 'As a team, reconstruct the failed workflow and the delegation incident. Cite the evidence for each handoff, the effects of changed access, blind spots and who may review this information.',
    checks: {
      handoff: 'Follows the recorded handoff from the OpenAI Agents SDK to LangSmith.',
      failure: 'Finds both failed shell tests on one task, including the retry.',
      permissions: 'Compares expected and received access. Network and project write access exceed expectations.',
      use: 'Distinguishes reported network use from granted project write access. Data exposure remains unproven.',
      impact: 'Traces the security observations and downstream review using explicit links.',
      gaps: 'Identifies a missing release recipient and an inferred connection. The route through the gap is unverified.',
      access: 'Distinguishes a local owner and a manually reviewed export from a shared service with team permissions.',
    },
  },
};

export function order(first, mode) {
  if (mode === 'team') return ['workflow'];
  const cases = [first, first === 'policy' ? 'control' : 'policy', 'monitor'];
  if (mode === 'practice') cases.push('workflow');
  return cases;
}
