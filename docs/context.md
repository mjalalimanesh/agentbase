# Project context and bundle integrity

In a trusted project choose **Context**. Filter by path, resource family or agent. Open a bundle to inspect origin, manifest references and comparison results. **Skill sources** also links each project skill directly to this review. **Re-scan** refreshes the observations. No hook, script, installer or MCP client runs during this check.

## Document scope

The [document adapter](../crates/agentbase-backend/src/context/documents.rs) displays source path, agent, layer, byte count and a workspace-specific revision. Text stays out of this API. It checks the following locations.

- [Codex instructions](https://developers.openai.com/codex/guides/agents-md/) at CODEX_HOME or its default, and at the project root. At each level a nonempty AGENTS.override.md takes priority over AGENTS.md. An unreadable override prevents a reliable choice. Launch directories, trust, fallback names and size budgets remain unknown.
- Selected [Claude Code instructions](https://code.claude.com/docs/en/memory) in the user and project .claude directories, project CLAUDE.md and CLAUDE.local.md, plus immediate Markdown files in the two rules directories. These are candidates. Imports, conditions, managed files and nested folders can change applicability.
- Root Gemini, Cline, Windsurf, Cursor and Copilot candidates and selected immediate rule files. No full precedence model for those tools is claimed.
- File size only for the selected Codex memories, the inferred Claude Code project memory index and Cline memory-bank Markdown files. Memory contents are excluded from this scan.

## Skill and plugin evidence

The [bundle reader](../crates/agentbase-backend/src/context/mod.rs) starts with canonical [project skills](rust-backend.md#project-inventory). It includes immediate project plugins with plugin.json at the root or under .codex-plugin or .claude-plugin. It also checks known user caches for Claude Code, Codex, Cursor, Gemini CLI and OpenCode. These are candidate packages. Neither a version directory nor a matching manifest proves enablement.

The [metadata reader](../crates/agentbase-backend/src/context/metadata.rs) looks for release numbers, commit IDs, selected repository labels, [plugin dependencies](https://code.claude.com/docs/en/plugins/manifest-reference), package.json dependencies and [Codex skill](https://developers.openai.com/codex/skills/) MCP tool references in agents/openai.yaml. It reports at most 32 dependencies per bundle. A range or unrecognized version has no exact pin here. A matching MCP ID is a valid, non-disabled declaration in one examined Codex layer. Availability, overrides and authentication are separate questions. Arbitrary arguments, repository URLs, source credentials, server names and dependency URLs stay out of this response. File paths and allowed package labels remain local metadata.

Two independent checks can disagree.

| Reference | Scope and interpretation |
| --- | --- |
| Project skills-lock.json | For direct .agents/skills children, compare the declared computedHash using the [documented v2 algorithm](https://github.com/vercel-labs/skills/blob/main/README.md#lock-file-content-hash). It normalizes CRLF in text files and excludes selected metadata and cache names. Older formats, unknown hashes and incomplete reads remain unverified. |
| Private pin | Compare all included relative file names and exact bytes using a separate SHA-256 digest with a version prefix. Excludes .git. File permissions and empty folders are outside the digest. A missing pin means no reference was supplied. |

Review the actual files and the origin independently. A mismatch means different bytes under the selected algorithm. An absent origin or incomplete scan is weaker evidence. A lock stored alongside a bundle can change with it. Neither check authenticates a publisher. A moving filesystem can yield mixed observations. The reader excludes linked entries and rejects non-regular files. A tree with unsupported entries is left unverified. The [digest tests](../crates/agentbase-backend/src/context/digest.rs) include published v2 vectors. Limits include 256 candidates, 512 files and 8 MiB per bundle, depth 12 and a combined hash budget of 12,000 entries and 64 MiB.

## Reviewing a pin

1. Choose **Review pin** and verify the exact digest and relative path. Confirm **Save pin**. The worker rescans before accepting it. Changes to either the reviewed digest or prior pin require a fresh review.
2. After a change, **Review mismatches** shows affected bundles. Compare the previous and current digest before replacing the pin. This never updates the native lock or bundle.
3. **Remove pin** deletes the selected workspace reference. A missing bundle still has a removable reference. A scan gap can also explain its absence.

The [private store](../crates/agentbase-backend/src/context/pins.rs) retains up to 256 local pins per workspace until removed. Each contains a resource ID, digest and time. The current pin is separate from history and activity. Access is restricted to the local authenticated project API. Linux was tested. See the [adapter tests](../crates/agentbase-backend/src/context/tests.rs), [API exercise](../scripts/test-context.mjs) and [desktop and phone workflow](../scripts/test-context-browser.mjs).
