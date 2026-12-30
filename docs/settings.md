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

## Edit and restore on Linux

1. In a trusted project open **Settings** and select Edit beside a supported boolean. Choose an existing local or shared project file. User settings are read-only.
2. Preview the key, old and new values, destination and revisions. Review the scope. In particular, changing `disableAllHooks` can affect executable commands, status lines and file suggestions as described in the [Claude Code hook reference](https://code.claude.com/docs/en/hooks).
3. Confirm **Apply change**. A stale preview requires a fresh review. The [writer](../crates/agentbase-backend/src/edits.rs) preserves existing bytes around the change, including comments, unknown keys and line endings. Invalid types and duplicate keys block edits.
4. Under **Recovery copies**, preview restoration and confirm **Restore file**. Full restoration requires an exact match for the post-edit revision and saves a new copy of the displaced revision.
5. When a later edit blocks restoration, choose **Preview selective undo**. The [three-way check](../crates/agentbase-backend/src/edits/reconcile.rs) compares the current property with the exact property written by AgentBase. For Codex it compares the scalar token. For hooks it compares the complete hooks property because array positions may have moved. If they match, the preview uses the saved field from the protected copy and preserves other edits. Reintroducing a command requires a matching script revision. A change to the same property or an older copy with no comparison evidence blocks selective undo. Inspect that conflict locally. A new preview is required if the file changes while the dialog is open.

Recovery stores the complete prior text, which can include secrets. Copies are unencrypted, local files with mode 0600 under the private workspace's `recovery/` directory. Only metadata is sent to the UI. A successful edit retains at most 20 valid copies per workspace. Interrupted attempts may leave additional files. Delete a reviewed copy individually. Deleting history leaves copies alone. Protect external backups separately.

The [replacement operation](../crates/agentbase-backend/src/replacement.rs) pins the directory, takes an advisory lock, rechecks identity and content, syncs a private copy and staged file, then uses Linux atomic exchange. It verifies the displaced file and attempts to reinstate a late outside edit. A conflicting replacement during this check may require manual recovery. Use a local filesystem supporting atomic exchange. Symlinks, multiple hard links, unsupported permissions, unsafe owners and non-regular targets are rejected. Unix permission bits are preserved. Extended attributes, ACLs, writes through previously open file handles and power failure are outside the guarantee. If interrupted, inspect any remaining `.agentbase-*.tmp` files and recovery copies before retrying.

[Linux tests](../crates/agentbase-backend/tests/edits.rs) cover retention, changes to other layers, malformed copies and byte-exact undo. [API tests](../scripts/test-edits.mjs) verify authentication, confirmation, directory trust, alias refusal and omission of file contents. The browser test exercises cancellation, concurrent modification, fresh review, successful apply, rollback and deletion at 390 pixels.

## Seeded recovery exercise

The [scripted Chromium exercise](../scripts/test-recovery-browser.mjs) opens a project with a user network flag set to true, an explicit workspace-write sandbox and a project override set to false. Health identifies the disabled declaration. Settings links the conflict to the project file, explains the trust assumption and previews potential outbound access. The script enables access, restores the exact file including CRLF and verifies selective undo with a subsequent outside comment. In a Linux production build run, the cumulative times from project navigation were 543 ms to locate the declaration, 677 ms to verify the source and 1,998 ms through exact recovery. These are automated UI timings. Runtime enforcement and human diagnosis time remain unmeasured.

## Codex TOML

The Codex view reads the user file under CODEX_HOME (default `~/.codex/config.toml`) and the selected project root's `.codex/config.toml`. See the [Codex configuration layers](https://developers.openai.com/codex/config-basic/) and [field reference](https://developers.openai.com/codex/config-reference/). AgentBase compares only those files, assuming a trusted project and execution from its root. Trust in AgentBase is independent of Codex trust. Deeper folders, active profile files, system and managed configuration and launch flags may change the result. Codex has no separate local override modeled here.

The [adapter](../crates/agentbase-backend/src/codex.rs) maps sandbox mode, default permission profile, approval policy, workspace network access, web search and the hooks feature. It counts additional writable roots and MCP declarations without returning their text. Unsupported higher-priority values, mixed permission models and malformed input leave scope unknown. A profile name alone cannot describe its permissions. Workspace network access applies to the workspace-write sandbox. Search availability is a separate declaration. The never approval policy can prevent escalation requests and cause operations to fail.

On Linux, review an existing top-level search or approval value, workspace network flag or hooks feature flag. Only supported scalar replacements are accepted. User configuration, custom profiles, granular approvals, sandbox mode, new keys and unrecognized values stay read-only. The [TOML tests](../crates/agentbase-backend/tests/codex.rs) cover override paths, mixed scopes, invalid values, comments, Unicode, line endings, stale previews, protected copies and exact restore. The project browser suite changes and restores a search setting. Recovery is shared across project settings and hooks.

## Change sets on Linux

Open **Settings → Change sets** and select values in any combination of the two Claude Code project files and the Codex project file. Existing supported files only. Claude Code also supports unsetting a boolean to reveal a lower-priority declaration. Check the current declarations on the individual agent tabs first. Codex only accepts replacements of recognized, editable values. Handler editing remains a separate [hook workflow](hooks.md).

1. Preview the files, exact key changes, revisions, skipped entries, scope and impact. An unchanged request has an empty file diff. The preview is passive.
2. Confirm the change set. The [writer](../crates/agentbase-backend/src/edits/batch/mod.rs) rechecks the reviewed inputs, takes one advisory lock per parent directory, and saves all prior files to one protected record before the first replacement. Each write uses the same Linux exchange procedure as a single edit. Files are replaced one at a time. Other readers can observe intermediate states.
3. Review each file under **Change set recovery**. The first status describes the writer's progress. The second compares current bytes with both recorded revisions. An incomplete record can mean an interruption during a write. Re-scan after a timeout before retrying.
4. On a handled failure the writer attempts to roll back verified replacements in reverse order. It preserves subsequent outside edits. To recover after interruption, preview recovery for that set. Untouched, already restored, inaccessible and conflicting files are skipped with reasons. An uncertain write requires an exact match for the proposed bytes. The normal selective undo rules apply to completed replacements. An unresolved conflict needs manual review. Confirm only the listed files. Recovery itself creates another reversible record.

The [journal](../crates/agentbase-backend/src/edits/batch/journal.rs) contains prior file contents and may contain secrets. It is private and unencrypted, stored under the workspace's changes/ directory. AgentBase replaces each mode-0600 record via a synced staging file. A hard interruption may leave a private .part file. No original text enters SQLite, exports or the UI. New sets stop at 16 records, with up to four additional slots for recovery. Delete an individually reviewed set to free space. Keep unfinished records until every file has been checked. The file and filesystem limits from single-edit recovery apply here as well.

The [eight Rust tests](../crates/agentbase-backend/src/edits/batch/tests.rs) cover failure and simulated interruption after each of three exchanges, competing edits during rollback, protected storage, capacity, malformed inputs, symlinks, reopening and byte-exact restoration. The interruption fixture unwinds before saving the post-exchange progress, then reopens the project. It does not simulate power loss. The [API](../scripts/test-changes.mjs) and [Chromium](../scripts/test-changes-browser.mjs) exercises include an empty second diff and recovery that preserves an outside field and skips a conflicting file.

## Additional read-only integrations

Under **Settings → Other agents**, choose an integration. Sources are ordered from low to high priority. A winning value is the highest supported file declaration in that list. The view does not supply runtime defaults. A more authoritative invalid file, unsupported value, duplicate key, unreadable path or uncertain tie prevents a reliable winner. A readable value at a higher level can still win while coverage remains incomplete.

| Integration | Paths checked in order | Selected scalar settings |
| --- | --- | --- |
| [OpenCode](https://opencode.ai/docs/config/) | User ~/.config/opencode, project root, project .opencode, each with opencode.json or opencode.jsonc | snapshots, compaction.auto and user-only update |
| [Pi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/configuration.md) | ~/.pi/agent/settings.json or an absolute PI_CODING_AGENT_DIR override, then .pi/settings.json | compaction.enabled, hideThinkingBlock and [user-only defaultProjectTrust](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/settings.md) |
| [Gemini CLI](https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md) | ~/.gemini/settings.json then .gemini/settings.json | tools.sandboxNetworkAccess, security.disableYoloMode, general.checkpointing.enabled and privacy.usageStatisticsEnabled |

The [reader](../crates/agentbase-backend/src/layers.rs) treats two JSON variants at one OpenCode level as ambiguous. Pi and Gemini CLI inspection accepts strict JSON. None of these three integrations has a separate local layer modeled. System policy, remote configuration, startup flags, project trust, ancestor directories, other root overrides, defaults, restarts and variable expansion can affect runtime behavior. No custom references are evaluated. Claude Code and Codex have their own settings views. For the remaining 13 registry entries, settings coverage is unknown.

[Isolated tests](../crates/agentbase-backend/tests/layers.rs) verify overrides, precedence, missing sources, unknown combinations, links and private-value omission. The [browser workflow](../scripts/test-layers-browser.mjs) exercises all three through the authenticated API. These checks use synthetic files without executing the agents.
