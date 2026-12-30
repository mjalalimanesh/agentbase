# Profiles

A profile describes settings and local resources you want to use together. AgentBase stores versions in a private library on this computer. Each project pins its own version, target agents, local mappings and exceptions. Saving a version never advances an assignment automatically.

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
