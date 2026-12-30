# Integration coverage

These results describe AgentBase on Ubuntu 26.04 x86_64 with Rust 1.93.1 and Node 22.24.0. Inventory tests use isolated fixtures. For runtime activity, [offline checks](runtime-experiment.md) used installed Codex CLI 0.180.0 and Claude Code 2.1.358 with scripted responses. Pipe means explicitly connected CLI output. [Claude Code hooks](activity.md#claude-code-hook-input) require additional consent and manual setup. The [hook experiment](runtime-experiment.md#hook-experiment) includes successful and failed Read calls in both direct and delegated sessions with verified parent links. Idle, waiting, permission request and denial hooks have synthetic delivery tests only. Selected events cover lifecycle and selected tool outcomes only. No real provider or private configuration was used. A file alone cannot establish installation, loading or session state. Windows and macOS behavior remains unverified.

[Inventory checks](../scripts/test-inventory.mjs) exercise each row in [isolated homes and projects](../scripts/lib/fixtures.mjs). The project roots apply under a discovered project. Read lists resource families found on disk. Copy means a global copy into the primary skill directory was verified. The other write operations below have narrower coverage. [Settings](settings.md) covers three Claude Code booleans, permission inspection and [six Codex fields](settings.md#codex-toml). [Additional read-only settings](settings.md#additional-read-only-integrations) cover selected keys for eleven agents. **Settings sources** means [counts or revisions only](settings.md#source-evidence-without-a-winner) for the other five. The matrix reflects synthetic Linux files, without live precedence checks. Linux project edits and restore are checked by [test-edits.mjs](../scripts/test-edits.mjs).

[Hooks](hooks.md) covers Claude Code settings and standalone Codex hook files. Only selected Claude Code project handlers have an editor.

The [Context view](context.md) independently inspects project skill files across these roots, selected instruction and memory locations, project plugin manifests and five user plugin cache layouts. The combined table below also includes legacy readers. Its Copy column describes the original skill library, outside the AgentBase project writer.

Security indicates [configuration checks](health.md) on selected files and [experimental inbox rules](inbox.md) on connected Codex and Claude Code streams. Only an event supplies runtime evidence. A linked configuration observation cannot establish a grant was used. The [profile library](profiles.md) supports settings for these two agents and local mappings for supported resources.

<!-- fixture-matrix -->

| Integration | Project skill roots | Read | Write | Live MCP | Activity | Trace | Security |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Claude Code | `.claude/skills` | Skills, rules, memory, plugins, MCP, Settings, Hooks | Copy, Settings (Linux), Hooks (Linux) | Ask | Pipe, hooks | Selected events | Yes |
| Codex | `.agents/skills` | Skills, memory, plugins, MCP, Settings, Hooks | Copy, Settings (Linux) | Ask | Pipe | Selected events | Yes |
| OpenCode | `.agents/skills` | Skills, plugins, MCP, Settings | Copy | Ask | — | — | — |
| Pi | `.pi/skills`, `.agents/skills` | Skills, rules, MCP, Settings | Copy | Ask | — | — | — |
| DeepSeek Harness | `.dsh/skills`, `.agents/skills` | Skills, rules, Settings sources | Copy | — | — | — | — |
| Cursor | `.agents/skills` | Skills, rules, plugins, MCP, Settings sources | Copy | Ask | — | — | — |
| Gemini CLI | `.agents/skills` | Skills, rules, memory, plugins, MCP, Settings | Copy | Ask | — | — | — |
| GitHub Copilot | `.agents/skills` | Skills, rules, MCP, Settings | Copy | Ask | — | — | — |
| Windsurf | `.windsurf/skills` | Skills, rules, memory, MCP, Settings sources | Copy | Ask | — | — | — |
| Cline | `.agents/skills` | Skills, rules, memory, MCP, Settings sources | Copy | Ask | — | — | — |
| Amp | `.agents/skills` | Skills, Settings | Copy | — | — | — | — |
| Continue | `.continue/skills` | Skills, MCP, Settings | Copy | Ask | — | — | — |
| Roo Code | `.roo/skills` | Skills, Settings sources | Copy | — | — | — | — |
| Goose | `.goose/skills` | Skills, Settings | Copy | — | — | — | — |
| Antigravity | `.agents/skills` | Skills, Settings | Copy | — | — | — | — |
| Hermes Agent | `.hermes/skills` | Skills, Settings | Copy | — | — | — | — |
| Zed | `.agents/skills` | Skills, MCP, Settings | Copy | Ask | — | — | — |
| Warp | `.agents/skills` | Skills, Settings | Copy | — | — | — | — |

<!-- fixture-matrix -->

**Ask** indicates that compatible declarations can be reviewed for [live MCP discovery](mcp.md). This requires a separate, expiring confirmation for each tool query or authorization. The SDK and transports are mocked in tests. A dash means no tested integration for that signal. Application WebSocket events report SkillHub operations.

The project [Traces view](traces.md) reads selected AgentBase, OpenAI Agents SDK, LangSmith and OpenTelemetry records. [Synthetic conformance cases](trace-format.md#examples) cover imports. An imported trace does not grant a coding-agent adapter a live tracing capability in this matrix.

## What was exercised

- [Skills](../packages/backend/src/services/scanner.ts) come from directory bundles with a readable SKILL.md. Project and global sources can be shared. The legacy `detected` flag counts matching paths, including some shared roots. It cannot establish installation or activity. Primary paths and project precedence are checked separately from canonical file identity. DeepSeek Harness only accepts direct bundles. Its global .system directory is reserved.
- [Harness checks](../scripts/test-harnesses.mjs) exercise Pi and DeepSeek Harness aliases, directory overrides, instruction writes, conflicting copies, mocked installation, removal and cleanup. Real CLI downloads, update support and third-party format compatibility remain unverified.
- [Instruction rules](../packages/backend/src/services/instruction-scanner.ts) include a separate generic AGENTS.md row and tool IDs outside the skill registry. Copilot uses the legacy instruction ID `copilot`. [Memory sources](../packages/backend/src/services/memory-scanner.ts) include read-only Gemini chat previews. [Plugin detection](../packages/backend/src/services/installed-plugins.ts) looks for version directories containing skills. File presence does not verify package integrity.
- [MCP discovery](../packages/backend/src/services/mcp-scanner.ts) reads selected JSON, JSONC and TOML sources. Malformed legacy inputs can disappear without a diagnostic. The [live client](../packages/backend/src/services/mcp-client.ts) supports stdio, HTTP and SSE subject to configuration and credentials. Authentication success, reliability of tool lists and permission enforcement remain unknown.

See [verification](verification.md) for reproduction commands and the local API baseline.
