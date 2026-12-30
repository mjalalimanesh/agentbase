# Project health

Open a project and choose **Health**. Inspect high-severity findings first. Expand a finding for the matching layer, a scoped evidence ID, its limitations and a review action. **Compare access** shows Claude Code and Codex declarations side by side. **Re-scan** reads the current files. The authenticated [health endpoint](rust-backend.md) writes no history and performs no live MCP discovery.

## Compare projects

With at least two configured projects, open **Health → Compare access → Compare projects**. Choose the runtime in each column and a project on the right. **Compare** reads both projects. Changing runtimes uses the same observations until you choose **Read again**. Each source link opens its own project. Switching projects clears the comparison.

- For the same runtime, **Different** highlights differing summaries with sufficient coverage. Different runtime models stay side by side without a comparison label. Equal counts can represent different files, rules, tools or identities. No badge can establish equality.
- The [access summary](../crates/agentbase-backend/src/health/access.rs) distinguishes a parsed empty layer from no parsed source. Unreadable, malformed, truncated or unsupported input can leave a partial result. An empty permission count gives no answer about effective access.
- MCP totals count declarations, including disabled entries and overlapping names. Authentication methods are hints. An empty tool filter list and a missing list have different meanings. A list count includes repetitions. Neither list length nor a server declaration verifies tool availability.
- Reads occur at separate times, within each configured project's normal trust boundary. There is no live MCP query, shared history, or special grant linking the projects. Use [linked worktree investigations](investigation.md#compare-linked-worktrees-on-linux) to compare earlier saved observations.
- The [two-project exercise](../scripts/test-access-browser.mjs) checks both runtime choices, a missing source, a malformed override, a failed refresh, a recovery and scoped links at desktop and narrow widths.

## Reading a result

A declaration describes configured access. Installation, availability, loading, tool invocation and completion each need separate evidence. The [activity view](activity.md) can establish some invocations and outcomes. It cannot establish which configuration an agent used. Unknown means there was no supported evidence. Inferences carry a hypothesis label.

- Claude Code columns count [file permission rules](settings.md) by tool and policy. Identical rule text with competing policies is reported even across layers. Broad allow rules and the Codex full-access sandbox deserve review. A narrower or managed rule can still constrain a session.
- [Codex file settings](settings.md#codex-toml) show selected sandbox or permission profile values, workspace network access, web search, shell approval policy and the hooks feature. Unsupported combinations stay unknown.
- [Hook checks](hooks.md) and literal MCP command arguments use the project root as a candidate working directory. A missing script is relative to this assumption. No PATH lookups, shell expansion, package installation, permission checks on executables or calls to a running server occur. A custom working directory can leave a target unresolved.
- Equal skill bodies in separate files produce one finding per extra copy. Multiple aliases to one canonical skill remain one resource. Check broken references in **Skill sources**. Opposite English lines beginning with always and never and matching literal text are a review hypothesis only. These checks cover root AGENTS.md, AGENTS.override.md, CLAUDE.md, CLAUDE.local.md and .claude/CLAUDE.md. Examples, mutually exclusive layers and exceptions can all produce false positives.
- Credential matching looks for selected literal assignments, token formats, private key markers, URL user information and sensitive query fields. Simple environment references can be distinguished from inline values. A match does not prove validity, use or disclosure. Encoded, split and unfamiliar formats can be missed. Review the file locally. Reports never include the matched fragment.

## Passive MCP coverage

[Claude Code scopes](https://code.claude.com/docs/en/mcp) include .mcp.json and the user and matching project sections of ~/.claude.json. [Codex MCP fields](https://developers.openai.com/codex/config-reference/) come from the selected user and project config.toml. Selected credentials, tool filters and transports are classified. Authentication methods are hints. Server names are represented by scoped IDs. A repeated ID means overlapping declarations for the same runtime. The winning server and actual authentication are unknown.

Cleartext HTTP and WebSocket URLs away from literal loopback hosts are flagged without DNS or network access. Loopback and TLS labels describe the URL only. No certificate or server identity is checked. Missing, malformed, ambiguous or unreadable sources are distinct from parsed empty lists. The scanner reads up to 512 KiB per configuration file and 128 servers per layer. The report shows up to 300 findings with the highest severity first. User files, unmanaged options and supported formats can change between reads.

## History

**History → Save snapshot** stores a private [project-only projection](../crates/agentbase-backend/src/configuration.rs) alongside the skill scan. It includes fingerprints of settings files and instructions, selected scalar values, counts and identities of writable roots, MCP entry revisions and selected hook handler, matcher and script revisions. The matching project section of the user MCP file stays out of project history. Raw files, names, URLs, executable text and script paths stay out of the projection. A hash is still private metadata.

**Compare** highlights changed executable declarations, including a changed script with an unchanged command, and possible permission expansions. A changed file can reflect whitespace or an unsupported option. New group positions, missing evidence or an unrelated edit can cause multiple rows. A disabled handler may never run. Results show differences between observations only. No actor or cause is inferred. Use [settings recovery](settings.md#edit-and-restore-on-linux) for the protected pre-edit copy. A snapshot alone cannot restore file bytes. Newly saved pairs also appear in [Inbox](inbox.md#review-saved-changes) when they contain a supported access expansion or changed executable hook.

## Verification

Run `cargo test --locked --test health` for synthetic credentials, conflicts, redaction, hidden inactive records, loopback addresses, malformed and oversized server lists, script-only changes and user scope. After building the worker and frontend, [API tests](../scripts/test-agentbase.mjs) cover unauthorized access and no storage side effects. The [project browser workflow](../scripts/test-project-browser.mjs) exercises loading, unavailable, empty and populated views, mobile and desktop, severity filters, source links and history review.
