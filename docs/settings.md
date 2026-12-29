# Project settings and permissions

The Rust preview's project Settings view compares three Claude Code sources. It can explain declarations on disk only. Check the runtime for active policy, workspace trust, organization-managed settings, session flags, custom configuration roots and recent reloads.

| Precedence among the files examined | Source | Scope |
| --- | --- | --- |
| 1 | `.claude/settings.local.json` | Personal project override |
| 2 | `.claude/settings.json` | Shared project configuration |
| 3 | `~/.claude/settings.json` | User defaults |

The [adapter](../crates/agentbase-backend/src/settings.rs) compares three documented booleans, `disableAllHooks`, `showTurnDuration` and `spinnerTipsEnabled`. When multiple files set different values, the highest readable declaration wins among these files. A malformed higher layer makes the winner unknown. Missing sources are distinguished from unsupported content. The [Claude Code precedence guide](https://code.claude.com/docs/en/settings) and [settings reference](https://code.claude.com/docs/en/settings-reference) describe exceptions beyond this small supported set.

The JSON reader accepts comments and trailing commas for inspection and flags extended syntax. Acceptance by a runtime is unknown. It rejects duplicate keys, inputs over 512 KiB, excessive nesting, wrong types and symlinked settings. Unmodeled top-level keys remain in the file. The preview does not return arbitrary JSON, environment values or raw permission patterns.

[Claude Code permission lists](https://code.claude.com/docs/en/permissions) combine across the inspected layers. For exactly matching rule text, the view shows deny before ask before allow. Rules are grouped by a project-specific fingerprint. Matching overlapping wildcards, evaluating shell commands and resolving actual permissions are out of scope. Tool classes and broad patterns are review aids. A broad allow rule may be constrained elsewhere.

Project history records only project and project-local rule metadata. An added allow or a removed ask or deny rule prompts review of a possible expansion. If a revision is missing or malformed, inspect the coverage warning before drawing conclusions. A different rule fingerprint may be a textual change without any access change. No historical value is attributed to a running agent.

[Isolated tests](../crates/agentbase-backend/tests/settings.rs) exercise precedence, conflicts, nested duplicates, unsafe links and omission of private values. The [legacy comparison](../scripts/test-settings.mjs) verifies the same project path and scope as the TypeScript MCP scanner. That scanner reads MCP declarations only. The [browser suite](../scripts/test-project-browser.mjs) exercises malformed and missing files, override resolution and a simulated permission expansion. Linux filesystem behavior is tested. See the [backend guide](rust-backend.md) for enablement and limitations.
