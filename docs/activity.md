# Local activity and timelines

AgentBase only reads sources that you connect. It never scans a process list, attaches to terminals, starts agents or sends runtime events over a network. You can use configuration features with collection off. Linux was tested with Codex CLI 0.180.0 and Claude Code 2.1.358 under [controlled conditions](runtime-experiment.md).

## Connect one session

1. From the AgentBase checkout run `npm run dev` with stable Rust, Node 22 and npm dependencies installed. Keep the server running. In a terminal for your runtime, set `AGENTBASE_BIN` to the absolute path of this checkout's `target/debug/agentbase-backend`.
2. In Settings, [review access](directories.md) to the directory containing your project. Open the project, choose Activity and review **Enable collection**. This gives permission to save metadata for this project only.
3. Run your normal noninteractive command from the selected project root. Choose a single stream and append the pipe shown below. Replace the placeholder in your own terminal. Your runtime can use external services, make changes and incur costs according to its permissions and account. The observer requires no provider token.

```sh
codex exec --json 'YOUR TASK' | "$AGENTBASE_BIN" observe codex --metadata-only
claude -p --verbose --output-format stream-json 'YOUR TASK' | "$AGENTBASE_BIN" observe claude-code --metadata-only
```

The pipe consumes stdout. The observer discards message bodies, prompts, paths, tool inputs, output text, free-form errors and unrecognized fields. Runtime stderr and the runtime's own storage are separate. Avoid redirecting raw JSON to disk or putting secrets in shell history. A pipeline normally reports the final process's exit code. Enable pipefail in a shell that supports it to detect a failed producer as well. A successful read cannot establish task success.

4. Visit Activity for a cross-project overview. Select a session to filter its timeline by runtime, tool, outcome, receipt time, ID or event name. Expand a step for evidence and any available duration, usage, reported cost and snapshot link. Costs and tokens are provider reports. Missing values are unknown.
5. Choose **Stop collection** to revoke writing. Re-enabling requires a new reader. On Linux the [reader](../crates/agentbase-backend/src/observe.rs) checks trust, the working directory and the original grant at one-second intervals while waiting on a pipe. It also checks before interpreting buffered records. The store verifies the grant again during each write. Stopping the reader closes its end of the pipe, which can interrupt a running CLI. No new disconnect record is saved after revocation. An unfinished session becomes unknown after the silence threshold. Stopping collection leaves earlier activity intact and removes supplementary worktree comparison data. **Delete activity** deletes only through the reviewed receipt. Later arrivals, settings, snapshots and recovery copies are separate.

## Read the evidence

Open [Inbox](inbox.md) to review grouped findings, failure evidence, timed exceptions and local notification preferences. For a failed event, choose [What changed?](investigation.md) to trace the steps, select a successful baseline and review a redacted report. New collections include coarse command categories and selected risk indicators. [Migration 003](../crates/agentbase-backend/src/schema/003.sql) disables collection in older databases until the updated consent is reviewed.

The [reader](../crates/agentbase-backend/src/observe.rs) expects one uninterrupted thread per pipe and a session start. A second ID stops ingestion. The [projection](runtime-experiment.md#event-version-1) uses hashed local IDs and allowlisted fields. It is private metadata. These streams are supplied by the local user and are unauthenticated runtime claims. A synthetic stream can produce the same records. File declarations, processes, user identity, parenthood and effective permissions cannot be proved by a session ID.

The latest saved snapshot **at receipt time** is attached to each new event when available. Save snapshots before and during a run to review configuration changes. A snapshot is a nearby observation. It cannot establish that a runtime loaded that version. Deleting a snapshot clears its links. A replay connects no additional snapshot to an already stored event.

The project view checks every 2.5 seconds while enabled. Home checks every 5 seconds. **Sessions**, **Running** and **Needs review** each show the 20 newest matches per project. Counts cover all retained sessions. Waiting, failed and unknown sessions, gaps, failed tools and reported errors warrant review. A run can complete after a runtime error. Select **Last action** to open the exact tool, file change or error and **From tool call** to see where a command category came from. Conflicting records suppress the action summary. **Review configuration** opens that project's current scan. A receipt older than one minute is insufficient to call an unfinished session running. Errors, incomplete streams and conflicting sequences stay visible. Refreshing does not restore missing evidence. The dashboard cannot infer quiet or idle behavior from silence. [Storage checks](../crates/agentbase-backend/tests/overview.rs) and a [29-session Chromium exercise](../scripts/test-overview-browser.mjs) verify the lists, action citations, recovery after an outage and removal of a selected project.

The [private SQLite database](rust-backend.md#local-storage-decision) retains at most 2,048 events per workspace and seven days of event metadata, whichever limit applies first. Cleanup runs on activity read and append. No always-on collector or cleanup process runs. Manual deletion leaves external backups untouched. The UI uses authenticated localhost requests. No raw runtime ingestion endpoint is exposed. [Linux revocation tests](../scripts/test-revocation.mjs), [API tests](../scripts/test-activity.mjs), [browser tests](../scripts/test-activity-browser.mjs) and [storage tests](../crates/agentbase-backend/tests/activity.rs) cover consent, redaction, retention, restart, partial replay, concurrent permission changes, deletion and unavailable services.

## Optional session context

Choose **Add session context** in an enabled project and review **Allow context**. This permits the following optional inputs. Ordinary readers still collect only the original projection. Changing either consent setting invalidates existing readers, including those waiting for a partial record. Turning off collection clears both grants. The same review, deletion and retention limits apply to the extra metadata.

- Append `--checkout` to a stream reader for a start-time observation of the selected checkout. An observed branch is a workspace-scoped fingerprint of a supported local `refs/heads` name. Detached, invalid, non-ASCII and unsupported names stay unknown. Neither the actual name nor the commit is stored. Git is never executed.
- A [linked worktree](https://git-scm.com/docs/git-worktree) needs a regular `.git` pointer to a direct sibling's private worktree directory, plus an exact reverse `gitdir` pointer under the same trusted parent. Relative pointers, symlinks, other layouts and inaccessible sources yield no linked checkout. This evidence is attached to the start. It leaves project storage and permissions independent. Linux can also retain a scoped directory fingerprint for an explicitly requested [worktree comparison](investigation.md#compare-linked-worktrees-on-linux).
- On Linux use `--source-pid PID` to add a check of one selected writer and the checkout. The process must belong to this user, have the same project directory, and hold the same anonymous pipe open for writing on stdout. The [observer](../crates/agentbase-backend/src/activity/origin.rs) checks the match twice around the checkout observation. An exited process, a forwarded stream, a socket or restricted procfs access can leave the match unresolved.
- Environment fingerprints cover the current boot and the [mount and PID namespaces](https://man7.org/linux/man-pages/man7/namespaces.7.html). The process fingerprint includes the environment, PID and [process start ticks](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html). No environment variables, raw identifiers, executable names or command lines are retained. A matching pipe holder could be a wrapper or one of multiple writers. These checks cannot authenticate event authorship, agent installation or delegation.

For example, in Bash a developer can select the external process directly. Use an absolute trusted executable in the process substitution. Replace the task first.

```bash
exec {events}< <(exec codex exec --json 'YOUR TASK')
writer=$!
"$AGENTBASE_BIN" observe codex --metadata-only --source-pid "$writer" <&"$events"
exec {events}<&-
wait "$writer"
```

The observer records the first accepted start, independent of later replays. Search the project timeline using a displayed ID prefix to compare sessions. Match branches only within the same workspace. A checkout observed in the reader's directory cannot by itself establish the writer's location.

## Claude Code hook input

The [Claude Code hook reference](https://code.claude.com/docs/en/hooks) describes command handlers and the sensitive fields delivered on stdin. Review the executable path and the events you want to share. After granting additional context, configure only those events manually in your own Claude Code settings. For each command handler, supply an absolute, trusted binary path with the following arguments. Do not copy an unreviewed command from a project or add a second reader to the same handler.

```text
/absolute/path/agentbase-backend observe claude-hook --metadata-only
```

AgentBase installs nothing. A handler runs once for each delivery and can add latency. This one emits no output or permission decisions. A refusal returns 1, avoiding a blocking hook response. The selected root must be the process working directory and exactly match the hook's `cwd`. The [projection](../crates/agentbase-backend/src/activity/hook.rs) ignores transcript paths and all message bodies. Hooks can receive sensitive inputs even when a handler refuses to save anything. Remove the handlers to stop the runtime calling them.

| Events to select | What appears |
| --- | --- |
| SessionStart, UserPromptSubmit | Session and turn starts |
| Notification | Explicit idle_prompt means idle. A permission prompt or elicitation dialog means waiting. Other types are ignored. |
| SubagentStart, SubagentStop | A separate timeline scoped by the reported session and agent IDs. A link needs both starts. An internal helper can also generate these events. |
| PermissionRequest | Tool category and waiting state. Inputs, suggested rules and server details are discarded. The request has no invocation ID. No decision or execution is inferred. |
| PreToolUse, PostToolUse, PostToolUseFailure, PermissionDenied | Selected call, result, failure or explicit denial associated with a tool-use ID. The result can include a duration. |
| StopFailure, SessionEnd | A runtime error or a session end. An exit or subagent stop alone gives no task outcome. |

The [permission request hook](https://code.claude.com/docs/en/hooks#permissionrequest) can precede a delayed prompt notification. A later completion for a similar tool does not resolve a specific request. The [permission denial hook](https://code.claude.com/docs/en/hooks#permissiondenied) covers auto-mode classifier denials. Manual denials and other permission paths can be invisible. The observer supplies no permission decision, retry instruction or approval.

In the [hook experiment](runtime-experiment.md#hook-experiment), a successful Agent call could be followed by a failed Read in the child. Open the linked session to check the child's own evidence. A separate StopFailure signal sometimes went missing. Hook and pipe records use separate timelines even if a native ID matches. Avoid dual collection for the same run when counting activity. Hook deliveries are ordered by local database receipt. There is no reliable provider sequence for deduplication. Retried deliveries may appear twice. A containing session link requires retained starts in the same workspace and source. It describes a runtime-reported relationship. It cannot show who assigned a task, the content, or proof of a direct call at every level. Process ancestry and timing never establish that link.
