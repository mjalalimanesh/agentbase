# Local activity and timelines

AgentBase only reads streams that you connect. It does not monitor processes, attach to interactive sessions, start agents or send runtime events over a network. You can use configuration features with collection off. Linux was tested with Codex CLI 0.180.0 and Claude Code 2.1.358 under [controlled conditions](runtime-experiment.md).

## Connect one session

1. From the AgentBase checkout run `npm run dev` with stable Rust, Node 22 and npm dependencies installed. Keep the server running. In a terminal for your runtime, set `AGENTBASE_BIN` to the absolute path of this checkout's `target/debug/agentbase-backend`.
2. In Settings, add the trusted directory containing your project. Open the project, choose Activity and review **Enable collection**. This gives permission to save metadata for this project only.
3. Run your normal noninteractive command from the selected project root. Choose a single stream and append the pipe shown below. Replace the placeholder in your own terminal. Your runtime can use external services, make changes and incur costs according to its permissions and account. The observer requires no provider token.

```sh
codex exec --json 'YOUR TASK' | "$AGENTBASE_BIN" observe codex --metadata-only
claude -p --verbose --output-format stream-json 'YOUR TASK' | "$AGENTBASE_BIN" observe claude-code --metadata-only
```

The pipe consumes stdout. The observer discards message bodies, prompts, paths, tool inputs, output text, free-form errors and unrecognized fields. Runtime stderr and the runtime's own storage are separate. Avoid redirecting raw JSON to disk or putting secrets in shell history. A pipeline normally reports the final process's exit code. Enable pipefail in a shell that supports it to detect a failed producer as well. A successful read cannot establish task success.

4. Visit Activity for a cross-project overview. Select a session to filter its timeline by runtime, tool, outcome, receipt time, ID or event name. Expand a step for evidence and any available duration, usage, reported cost and snapshot link. Costs and tokens are provider reports. Missing values are unknown.
5. Choose **Stop collection** to revoke writing. Re-enabling requires a new reader. A blocked reader may remain attached until the next line or EOF. Stopping the reader can close the pipe, which may affect a running CLI. Stopping collection leaves earlier records intact. **Delete activity** deletes only through the reviewed receipt. Later arrivals, settings, snapshots and recovery copies are separate.

## Read the evidence

Open [Inbox](inbox.md) to review grouped findings, failure evidence, timed exceptions and local notification preferences. For a failed event, choose [What changed?](investigation.md) to trace the steps, select a successful baseline and review a redacted report. New collections include coarse command categories and selected risk indicators. [Migration 003](../crates/agentbase-backend/src/schema/003.sql) disables collection in older databases until the updated consent is reviewed.

The [reader](../crates/agentbase-backend/src/observe.rs) expects one uninterrupted thread per pipe and a session start. A second ID stops ingestion. The [projection](runtime-experiment.md#event-version-1) uses hashed local IDs and allowlisted fields. It is private metadata. These streams are supplied by the local user and are unauthenticated runtime claims. A synthetic stream can produce the same records. File declarations, processes, user identity, parenthood and effective permissions cannot be proved by a session ID.

The latest saved snapshot **at receipt time** is attached to each new event when available. Save snapshots before and during a run to review configuration changes. A snapshot is a nearby observation. It cannot establish that a runtime loaded that version. Deleting a snapshot clears its links. A replay connects no additional snapshot to an already stored event.

The project view checks every 2.5 seconds while enabled. Home checks every 5 seconds and displays up to 20 recent sessions per project. Counts cover all retained sessions. A receipt older than one minute is insufficient to call an unfinished session running. Errors, incomplete streams and conflicting sequences stay visible. Refreshing does not restore missing evidence. The dashboard cannot infer quiet or idle behavior from silence.

The [private SQLite database](rust-backend.md#local-storage-decision) retains at most 2,048 events per workspace and seven days of event metadata, whichever limit applies first. Cleanup runs on activity read and append. No always-on collector or cleanup process runs. Manual deletion leaves external backups untouched. The UI uses authenticated localhost requests. No raw runtime ingestion endpoint is exposed. [API tests](../scripts/test-activity.mjs), [browser tests](../scripts/test-activity-browser.mjs) and [storage tests](../crates/agentbase-backend/tests/activity.rs) cover consent, redaction, retention, restart, partial replay, concurrent permission changes, deletion and unavailable services.
