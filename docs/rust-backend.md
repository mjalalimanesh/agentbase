# Rust backend

## Project inventory

The [registry](../crates/agentbase-backend/src/registry.rs) declares independent capabilities. The [matrix](integrations.md) covers the combined application. Legacy Fastify operations retain their existing ownership. The Rust project scanner is read-only.

A [workspace](../crates/agentbase-backend/src/model.rs) has a canonical project identity and an optional worktree identity. A local .git directory with a regular HEAD file is a filesystem observation. Project discovery does not infer branches or follow linked worktree pointers into another directory. Different discovered project paths are separate workspaces, including linked checkouts until a verified relationship is available.

- Project, worktree, resource, revision and session IDs use separate domains and length-delimited inputs. A resource uses its workspace and canonical relative source path. Its revision also includes the bytes of SKILL.md. Assets and scripts are reported by directory presence only. Content in those directories does not change that revision.
- A session identity requires a runtime ID, workspace and native session ID. The parent field is optional. Discovering a skill never creates a session. Each consumer has a preferred visible path. A shared path alone leaves configuration, installation and active session unknown.
- The legacy project ID remains the UI lookup key. Worker identities are local to this machine and path layout. IDs do not grant access. A move changes path identity. Hashes of low-entropy inputs can still be sensitive.

## Compatibility

Build the app and run `npm run verify:parity`. The [comparison](../scripts/test-inventory.mjs) sends identical projects to the compiled scanners and compares integration ID, preferred visible bundle path and presence of scripts, assets and references. The Linux fixture has 42 per-agent rows for 10 physical skill files. Two invalid metadata files and a dangling link produce gaps. The registry is independently compared with the observed legacy capabilities, including project root precedence. Regenerate the matrix from those verified declarations with `node scripts/test-inventory.mjs --rust --write`.

Intentional differences from the TypeScript scanner follow.

- The [Rust adapter](../crates/agentbase-backend/src/inventory.rs) emits one record per canonical source, an ordered consumer list, an observation time in Unix milliseconds and explicit gaps. It excludes global resources, plugin caches, body text, descriptions and arbitrary frontmatter. The original detail pages still load their existing content.
- The scanner accepts ordinary Markdown and supported YAML or JSON maps with closing delimiters. Invalid encodings, executable or unsupported metadata, symlinked SKILL.md files and oversized inputs are excluded. Auxiliary directory flags require real directories. Aliases to bundles under known skill roots in the same project are allowed. External links, broken links, cycles and paths that cannot be represented unambiguously are reported. Hard links are distinct by path.
- Directory depth follows the legacy depth-5 walk. DeepSeek Harness only consumes immediate bundles. When aliases compete, a native path wins over a shared path, followed by lexical ordering. Scans are bounded to 1 MiB per file, 10,000 directory entries, 1,000 physical bundles and 100 gaps. Truncation indicates incomplete evidence. A scan is a series of observations, without an atomic snapshot of the whole filesystem.
- The [Unix reader](../crates/agentbase-backend/src/local.rs) opens canonical file paths component by component without following links. The non-Unix read fallback and Windows casing, junctions and path normalization are unverified.

## Running the preview

Run `npm run dev` with stable Rust and installed npm dependencies for Vite and Fastify. Use `npm start` to build the production UI, server and worker and serve them together. After building, `npm run preview` starts the same app without rebuilding. Use it only for trusted, current builds.

Both [development](../scripts/develop.mjs) and [production](../scripts/start.mjs) launchers [select the worker](../scripts/lib/source-worker.mjs) from the source checkout. They honor CARGO_TARGET_DIR. A trusted absolute AGENTBASE_BIN overrides the automatic build. Rebuild with `cargo build --workspace --locked` after Rust changes. The standalone CLI never searches inspected projects for a worker.

See [activity setup](activity.md) for the explicit stdin reader. The published npm package is unchanged.

## Transport and trust

Fastify remains the sole HTTP and WebSocket listener. The [bridge](../packages/backend/src/services/agentbase.ts) starts a short-lived process with HOME, USERPROFILE and optional CODEX_HOME and PI_CODING_AGENT_DIR overrides and sends one versioned JSON request on stdin. It accepts a bounded response on stdout, discards stderr and sets a 15-second timeout. Four workers may run concurrently. Up to 12 more requests can wait for 2.5 seconds in arrival order. Project discovery and trust checks happen after admission. Disconnected clients leave the queue. The bridge never retries an operation already handed to a worker. A full queue or expired wait returns 503. Check the current state before retrying a write after a connection loss. Requests are capped at 1 MiB and responses at 16 MiB. The reader has no listening port or token bootstrap. Subprocess startup is a cost per operation. A local CLI [restart test](../scripts/test-agentbase.mjs) and [parity run](../scripts/test-inventory.mjs) exercise the same protocol.

All [AgentBase endpoints](../packages/backend/src/routes/agentbase.ts) require x-skillhub-token. See [local access](#local-access) for credentials and limitations. GET /api/agentbase/activity and GET /api/agentbase/inbox return separate cross-project summaries for configured, trusted directories. GET /api/agentbase/notices exposes only opaque notification keys when enabled. Linux [directory access](directories.md) uses `/api/agentbase/directories`. Project endpoints use `/api/agentbase/projects/:id`. New operations require a loopback bind and peer. Browser origins must match the host or, during development only, the documented local Vite origins. A reverse proxy that makes remote requests appear local is outside this trust boundary. Responses use no-store. No query parameters carry credentials.

The caller provides a legacy project ID. Fastify resolves it from currently discovered, configured projects, rejects ambiguous IDs and verifies the trusted parent. Rust rechecks that the project is a real immediate child. On Linux both the host and worker validate the current parent directory grant. Startup and preferences cannot restore access. Directory review is the sole writer. Protect the local account, the CLI token and its configuration. The registry and worker are internal APIs, with envelope version 1.

| Method and suffix | Action |
| --- | --- |
| GET /inventory | Read current sources. With no worker configured returns enabled false. No database is opened. |
| GET /inbox | Evaluate [grouped findings](inbox.md) against current file observations and retained runtime evidence. |
| POST /inbox | Confirm a review decision, timed exception or preference change using the reviewed stamp. |
| GET /health | [Passive findings and access comparison](health.md) without live MCP queries or history writes. |
| GET /context | Read [instructions, memory metadata and bundle evidence](context.md), including existing private pins. |
| POST /context/pins | Confirm one reviewed digest change or removal with the resource ID and previous pin. |
| GET /hooks | Read selected [hook declarations](hooks.md) and check project script targets. |
| GET /settings/layers | Inspect the [sixteen additional read-only integrations](settings.md#additional-read-only-integrations) including source-only evidence. |
| GET /settings/codex | Read user and root project [Codex settings](settings.md#codex-toml). |
| GET /settings | Inspect [Claude Code settings](settings.md) and permission declarations without executing hooks. |
| POST /settings/preview | Preview a typed project edit or restore. Never send a path. |
| POST /settings/apply | Supply the identical edit, its preview token and confirm true. Changes to the source or inspected layers require a fresh preview. |
| GET /profiles | Read the [private library and mapping catalog](profiles.md#local-contract) on Linux. |
| POST /profiles/query | Validate and review a draft, inspect a pinned version, compare a selection or preview rollback. |
| POST /profiles/write | Confirm a library operation, assignment, drift record, application or rollback. |
| GET /changes | List [multi-file recovery records](settings.md#change-sets-on-linux) and current revision status. |
| POST /changes/preview | Preview supported updates or recovery of a change set. |
| POST /changes/apply | Submit the reviewed request, token and confirm true. Inspect the outcome and individual file states. |
| DELETE /changes | Delete a selected protected change set by ID with confirm true. |
| GET /settings/backups | List recovery metadata without file contents. |
| DELETE /settings/backups | Supply one recovery ID with confirm true to remove that copy. |
| GET, DELETE /traces/v1 and POST subroutes | [Preview, save, query and delete local workflow evidence](traces.md#local-http-api-v1). |
| GET /activity | Read private event metadata and session summaries. |
| POST /history/worktree and /activity/worktrees | [Save comparable observations and investigate verified sibling checkouts](investigation.md#compare-linked-worktrees-on-linux) with additional consent on Linux. |
| POST /activity/investigate | [Reconstruct events and compare selected runs](investigation.md) within this workspace. |
| POST /activity/consent | Set enabled, optional connections (defaults to false) and confirm true. Changing either grant invalidates existing readers. |
| DELETE /activity | Delete through the reviewed receipt ID with confirm true. |
| GET /history | Initialize or open private history, prune expired rows and return summaries. |
| POST /history | With capture true, rescan and save a redacted snapshot. |
| POST /history/compare | Compare from a saved ID to a second ID or, when omitted, a fresh observation. This saves no snapshot. |
| DELETE /history | With confirm true delete through the selected ID. Newer captures are retained. |

Missing authentication returns 401. Invalid input returns 400. Untrusted origins, projects or nonlocal access return 403. Missing projects or records return 404. Ambiguity, stale previews and no-op edits return 409. Unsupported edits return 422. Disabled or missing binaries and unsafe storage return 503 for dependent operations. Read-only inventory and legacy resources remain available independently of history.

## Local storage decision

The [storage tests](../crates/agentbase-backend/tests/history.rs) verified count and age limits, list and point queries, committed and uncommitted transactions across reconnects, workspace isolation, future schema rejection, private file permissions and purge. The CLI suite verifies persistence across independent worker and server processes. SQLite provides local transactions and indexed queries without another service. These checks cover a clean process restart and closing an open transaction. They do not simulate disk failure or power loss.

- Use bundled SQLite under `~/.skillhub/agentbase/<workspace-key>/history.sqlite3`. New state directories are private (0700) and the database uses 0600. On Linux, the owner must control each application directory and the parent .skillhub must not be writable by group or others. If history is unavailable, inspect ownership and permissions before choosing whether to restrict an existing directory. AgentBase leaves existing permissions alone. Writes are disabled on non-Unix platforms.
- The [worktree schema](../crates/agentbase-backend/src/schema/008.sql) binds an optional extra projection to one snapshot and removes it on a grant change.
- The [trace schema](../crates/agentbase-backend/src/schema/007.sql) holds projected workflow evidence and a generation for the preview check. Traces have their own retention and deletion controls.
- The [origin schema](../crates/agentbase-backend/src/schema/006.sql) adds narrow extra consent and session-start metadata deleted with its event. See [activity](activity.md#optional-session-context).
- The [inbox schema](../crates/agentbase-backend/src/schema/005.sql) adds expiring decisions and notification preferences. The [change index](../crates/agentbase-backend/src/schema/009.sql) keeps a bounded summary for each new pair of saved snapshots. Both foreign keys cascade on deletion. The [snapshot schema](../crates/agentbase-backend/src/schema/001.sql) and [activity schema](../crates/agentbase-backend/src/schema/002.sql) use PRAGMA user_version. Apply migrations inside an immediate transaction and reject newer versions. Older builds must never silently recreate or downgrade unsupported stores.
- The [snapshot projection](../crates/agentbase-backend/src/history.rs) retains revision and source IDs, consumer IDs, path fingerprints, layout flags, observed time, Claude Code project permission fingerprints, [project configuration metadata](health.md#history) and gap reasons. Names, file contents and free-form diagnostics stay out of history. Treat the identifiers as private metadata. Store at most 50 snapshots per workspace for 30 days, pruned on save, list and load. There is no background cleanup. Deleting database rows cannot remove copies in external backups.
- [Comparison](../crates/agentbase-backend/src/comparison.rs) reports changes in content, consumers and directory flags. A unique equal-content pair at different paths is a possible move. Missing records may reflect loss of coverage. Snapshot IDs identify observations, without implying which actor changed a file or whether a runtime used it.

## Local access

AgentBase assumes one trusted user on one machine. Run it directly on loopback. Do not forward the port, share the account or put the service behind a remote proxy. Browser checks help separate websites. Native programs on the same machine can supply their own request headers and obtain a browser credential. The server offers no isolation between local users. Shared deployment needs the [separate identity design](traces.md#access-boundaries).

- The [local guard](../packages/backend/src/services/local-access.ts) permits a loopback HOST of 127.0.0.1, localhost or ::1, a loopback peer and a matching local Host and port. The source development launcher additionally accepts the Vite origins on port 5173 at localhost and 127.0.0.1. Use the Vite proxy for both API requests and progress. The local server provides no cross-origin API access.
- Health remains public on loopback. The [UI bootstrap](../packages/backend/src/routes/auth.ts) requires a same-origin [Fetch Metadata header](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Sec-Fetch-Site) and an explicit browser request header. It returns a random credential shared by browser views during this server process. The UI retains it in memory. Restart the server to invalidate it. Requests use no-store. On an initial failure, check the local address and browser, then choose **Try again**.
- Every other API request requires the x-skillhub-token header. The [client](../packages/frontend/src/lib/api.ts) refreshes a stale credential and retries once only for the pre-handler rejection marked X-AgentBase-Auth. A downstream refusal or a lost response cannot trigger a credential retry on a write.
- Native integrations may use the separate [owner credential](../packages/backend/src/services/auth.ts) stored under ~/.skillhub/token. The server generates a 64-character lowercase hexadecimal token with mode 0600 on first use. On Linux, check ownership and mode if startup fails. The application directory must be a real directory owned by you with no group or other writes. A token must be a single-link private regular file. The server refuses unsafe or malformed credentials and leaves existing files intact. Restart alone does not rotate this file.
- The [progress feed](../packages/backend/src/services/progress.ts) accepts the exact /ws path, validates the handshake origin, then requires the credential as its first text frame within three seconds. It sends no updates until authentication succeeds. Extra commands, invalid credentials and URL parameters are refused. These are local unencrypted connections. See [OWASP WebSocket authentication and origin guidance](https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html#authentication-and-authorization). Application progress and observed runtime events remain independent.
- If enabled, request logs use method and response status. Keep headers, queries, credentials, provider events, backup contents and raw error payloads out of logs and reports. Never send a token in a link.
