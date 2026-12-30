# Profiles

A profile describes settings and local resources you want to use together. AgentBase stores versions in a private library on this computer. Each project pins its own version, target agents, local mappings and exceptions. Saving a version never advances an assignment automatically.

## Use a profile

1. Open **Projects**, select a project and open **Profiles**. Choose **New profile** to start from scratch. Save an empty profile or add a setting, a shared hooks switch or a local reference. Under each entry, select its dependencies and intended consumers.
2. Choose **Review version**. Check the entry changes and exact JSON. Saving only creates a library version. For **Import profile** or **Import update**, select a JSON file or paste the manifest. Verify its source independently.
3. Select agents and **Compare project**. Review the local and desired declarations for each target. A shared switch can affect all handlers. Claude Code uses the inverted field `disableAllHooks`, while Codex uses `features.hooks`. File precedence, runtime trust, launch flags and managed policy can change effective behavior.
4. Choose **Keep** for a local scalar, **Replace** to take the declared setting, **Override** to supply a target-specific value or **Skip** to exclude an entry. Map references to existing compatible resources on this computer. All potentially executable references require an explicit mapping, even with a matching revision. A different pin is a local exception. Inspect the actual local files before trusting them. A resource mapping records a relationship only. Provision any missing files separately.
5. Resolve pending dependencies. A dependency must be available for the same target or, for a cross-agent dependency, all its selected consumers. Skips, missing sources and unresolved rows can prevent application. A retained local scalar counts as available if declared. Analyzing a declaration cannot establish that its value will work for the dependent tool.
6. Use **Assign only** to save the review and keep project files unchanged, even with pending decisions. **Review application** appears when at least one setting is selected for writing. Inspect each file, access change and any local handlers before confirming. Only supported keys in existing Linux project files can change.
7. Use **Refresh comparison** after local edits. Ordinary comparisons do not write history. **Record check** saves counts against the current assignment. The difference count includes diverging scalar values, unresolved entries and differing pins, including retained local exceptions. A second application with no outstanding write has no file diff.
8. Use **Viewing version** and **Compare against** to inspect previous releases. **Preview rollback** covers the latest assignment or application. Selective recovery preserves unrelated local changes and explicitly skips files with conflicting edits. Review skips before reverting the assignment. For older file operations, use [change set recovery](settings.md#change-sets-on-linux).

## Portable manifest

A version 1 file can be as small as this.

```json
{
  "schema": 1,
  "name": "Local tools",
  "origin": null,
  "items": [
    {
      "slot": "hooks",
      "spec": {
        "kind": "hooks",
        "enabled": false
      },
      "requires": []
    }
  ]
}
```

Each slot is a unique lowercase ID with up to 32 letters, digits and hyphens. Start with a letter. A name or collection can contain up to 48 ASCII letters, digits, spaces and hyphens. Avoid identifiers that reveal private information. A label filter rejects common credential patterns but cannot recognize every secret. A revision is a 64-character lowercase hexadecimal digest over canonical data. Equal resources can be recognized across machines, so treat hashes and labels as potentially identifying. Review the exact export before sharing it.

| Kind | Portable fields | Scope |
| --- | --- | --- |
| `hooks` | `enabled` is a boolean | Inverse of Claude Code shared `disableAllHooks` and direct value of Codex project `features.hooks` |
| `claude` | `layer` is `project` or `local`, `key` is `disableAllHooks`, `showTurnDuration` or `spinnerTipsEnabled`, `desired` is `on`, `off` or `unset` | Change a declared boolean, add it or remove it from an existing file |
| `codex` | `key` is `web_search`, `approval_policy`, `sandbox_workspace_write.network_access` or `features.hooks`, `value` is an allowed [setting](settings.md#codex-toml) | Replace an existing supported project value |
| `resource` | `family` is `skill`, `instruction`, `hook`, `mcp` or `plugin`, with a `revision` and a list of `agents` | A content reference to material already on the destination machine |

The [parser](../crates/agentbase-backend/src/profiles/manifest.rs) checks all fields, rejects duplicates and unknowns, and verifies dependencies before canonicalizing. Up to 48 entries, 64 KiB including whitespace. Entry order, consumer order and dependency order are normalized. Every entry has a `requires` array of other slots. A missing, duplicate or cyclic dependency prevents import. Two entries cannot write the same setting. Output uses two-space indentation and a final newline.

A team or community release replaces null origin with `{"kind":"team","collection":"Core tools","release":1,"previous":null}` or its community counterpart. Import the first release first. An update must keep the origin, increment the release by one and identify the exact preceding manifest digest in `previous`. Distribution and publisher identity are outside AgentBase. Verify the origin and fingerprint with the publisher independently. A matching digest alone cannot establish trust.

The format has no fields for local paths, commands, scripts, prompt text, transcripts, arguments, endpoints, arbitrary configuration or private mappings. Resource content stays on disk. A simple hook revision includes both its declaration and the script contents. A supported MCP declaration uses a digest. Memory contents and unsafe, unrecognized, inactive or ambiguous declarations may be omitted. Check the gaps reported alongside the catalog. No import, comparison or application downloads anything, runs a script, connects to a server or launches an agent.

## Local contract

On Linux the [authenticated project API](rust-backend.md) exposes `GET /api/agentbase/projects/:id/profiles` for the library and catalog. Append `/query` for POST requests with actions `review`, `show`, `preview` or `revert`. Append `/write` for POST requests with `confirm: true` and an `operation` of `save`, `assign`, `check`, `undo`, `detach` or `delete`. The [HTTP fixture](../scripts/lib/profile.mjs) demonstrates the requests. The project must be trusted and the worker enabled. Review tokens are scoped to a workspace and bind the proposed operation to the relevant current observations. Stale or conflicting reviews return 409. These tokens provide concurrency checks only. Every route requires the local access token.

Private SQLite storage at `~/.skillhub/agentbase/profiles.sqlite3` uses mode 0600. [Schema 1](../crates/agentbase-backend/src/profiles/001.sql) retains up to 64 profiles, 64 releases each and 200 concurrent workspace assignments per profile. The latest 30 recorded operations per project and profile summarize differences and pending decisions. Detaching clears that assignment and its run history and leaves configuration alone. Deleting the latest head removes the profile and all versions only if it has no assignments in any project. An unassigned profile and its history persist until deletion. Independent [change sets](settings.md) retain protected local recovery copies, which may contain secrets. Removing a profile does not remove these copies.

A database transaction serializes assignments. File installation happens under the same reviewed [change set writer](../crates/agentbase-backend/src/edits/batch/mod.rs) as manual edits. This cannot make filesystem and database changes atomic. If the process stops after an exchange or before database commit, inspect change set recovery and compare again. Match the profile revision in the journal. Do not assume the assignment or any running agent saw the change.
