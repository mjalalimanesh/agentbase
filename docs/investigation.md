# What changed?

Use **Activity** to select a failed run, a failed tool or a runtime error. Choose **What changed?** or expand a particular failed event and choose **Investigate this step**. The preview uses only retained metadata. No task is launched and no file needs to be opened outside AgentBase.

1. Review the selected step. The default is the first failed or denied tool, then a failing terminal result, then an error record. A failed tool can coexist with a completed run.
2. Choose a different completed session in the same workspace or a [linked worktree](#compare-linked-worktrees-on-linux). Baselines with conflicting evidence, failed tools or runtime errors are excluded. The last successful result in the same known command category and tool class is preferred. Without a match, the last successful result for that tool class or the terminal outcome is used. Selecting a baseline means you consider it relevant. AgentBase cannot establish command or task identity.
3. Compare the [project snapshots](health.md#history) attached at receipt of the two selected events. Later snapshots stay separate. If a snapshot has expired, the view explains the gap. Matching snapshots give no coverage of unobserved edits between them. Within one project, **Open History** selects both observations.
4. Check the earlier steps and linked invocation. A result needs one open call with the same invocation ID and tool category in a continuous part of the same session. Missing records, competing calls, new turns and changes to the collection grant break that link. The result can still stand on its own. Recorded parent or direct child links must resolve without cycles, conflicts or missing parents. The two CLI streams supply no verified delegation links. Separately connected [Claude Code hooks](activity.md#claude-code-hook-input) can link a reported subagent to a containing session when both starts are retained. Chronology alone never creates a dependency.
5. Review **What remains unknown**. A denied tool result supports a reported denial. A nearby rule change can suggest a lead. The runtime may have loaded different files or the inputs, launch flags, environment, managed policy or dependencies may have changed.
6. Open the redacted preview before downloading a local text file. It includes scoped ID prefixes, outcomes, event and snapshot references, selected settings and counts. The report limits examples to the first event, the focus and up to three predecessors, the final event and selected changes. Review before sharing. Exported copies are outside local deletion and retention.

## Evidence contract

The local authenticated project operation `POST /activity/investigate` accepts a subject session ID, an optional baseline session ID and an optional focus evidence ID. All are 64 lower-case hexadecimal characters. The response is a version 1 report with normalized steps, an optional comparison and the same summary as the download. Only the workspace's stored evidence can be selected. Missing records return 404. Inconsistent choices return 422. There is no unredacted report route.

[Input classification](../crates/agentbase-backend/src/activity/context.rs) is deliberately narrow. It recognizes selected literal command prefixes and projects a category, such as test or build. It can also record a small set of indicators about sensitive filenames, credential patterns, privilege requests, recursive removal, transfer options and changes to configuration files. A path match alone cannot show file access. Wrappers, aliases, quoting, pipelines and unsupported formats can defeat classification. No prompt, path, command text or argument digest is retained. Upgrading an older activity database revokes its previous collection permission. Review the updated [opt-in](activity.md) before reconnecting.

## Verified scope

- [Rust tests](../crates/agentbase-backend/tests/investigation.rs) compare the complete [expected report](../crates/agentbase-backend/tests/fixtures/investigation.txt) after substituting only deterministic aliases for local IDs. They exercise a denial, a later settings change, a linked session, a missing start, conflict refusal, deleted evidence and an unrelated display preference change during an otherwise successful run with a failed command.
- The [API exercise](../scripts/test-activity.mjs) compares a failed Codex run with a completed Claude Code run. No matched command was available. Authentication, invalid selections, missing evidence and redaction were checked.
- [Chromium](../scripts/test-investigation-browser.mjs) selected a synthetic denial, matched a successful test command, showed the read-only sandbox change and skill change, verified the downloaded preview, followed event and snapshot citations, handled a service outage and cleared stale results after deletion. One Linux scripted run took 733 ms from opening Activity to finding the failure and 863 ms total to display the comparison. This measures automation on a small fixture. Human diagnosis time and accuracy remain unmeasured.

## Compare linked worktrees on Linux

Use this when a task worked in one local checkout and failed in another. You choose the two runs. AgentBase checks the worktree relationship, while task equivalence and the responsible policy still need human review.

### Before each run

1. Use a main checkout and a linked worktree, or two linked worktrees. Keep them and the main repository directly under the same trusted parent. Both selected checkouts must appear in Projects.
2. In each project, enable collection and [additional context](activity.md#optional-session-context). Open **History → Save worktree snapshot**. Read the disclosure and confirm. This saves ordinary local history and a second projection with repository-specific fingerprints. A regular snapshot has no cross-checkout data.
3. Connect the session with `--checkout` or a verified source PID as described in [Activity](activity.md). A connected Claude Code start hook can also provide checkout evidence. Before the next run, check that the most recent snapshot is marked **worktree**. A later ordinary snapshot supersedes the earlier one for new events.

### Investigate

Open the failed step and select **What changed?** Under **Baseline project** choose another configured project and click **Check worktree**. Only the selected project is checked for eligible runs. Choose a completed run without recorded tool failures. Each run's timeline, event and snapshot links open its own project. Snapshot numbers can repeat. The report includes worktree ID prefixes to disambiguate them. Reselect the other project after a page reload.

A comparable configuration requires retained worktree snapshots on **both** events under the original grants. Otherwise the view can still compare eligible steps and outcomes. Saving now cannot establish earlier configuration. A diff compares separate filesystem observations. For example, Claude Code permission changes can appear beside a Codex denial. That alone cannot explain the denial.

### Boundaries and cleanup

- The [checkout reader](../crates/agentbase-backend/src/activity/origin.rs) recognizes a narrow [Git layout](https://git-scm.com/docs/git-worktree) with a main .git directory, objects directory and HEAD. A linked worktree needs an absolute .git pointer, a matching reverse gitdir file, and [commondir](https://git-scm.com/docs/gitrepository-layout) containing `../..`. Relative gitfile paths, symlinks, bare repositories, separate Git directories and filesystems without usable directory creation times are unsupported. No Git command runs in AgentBase.
- The check uses path, device, inode and creation time fingerprints and rechecks the relationship around a query. These are local observations. They do not authenticate a repository, runtime or commit. Never use untrusted projects as proof of identity.
- The [comparison](../crates/agentbase-backend/src/investigation/worktrees.rs) requires a single retained start per session, a matching current checkout and events collected under the current additional grant. It locks the two stores in consistent order while checking grants and evidence. Activity and configuration remain in separate project stores.
- Saving makes an extra filesystem pass in a repository-specific identity space between two normal scans. A mismatch between the two ordinary observations rejects the save. The filesystem can still change between reads. Comparable fingerprints can link private facts across consenting checkouts and must stay private. The comparison does not create an additional project database.
- The [extra projection](../crates/agentbase-backend/src/schema/008.sql) expires or is deleted with its snapshot. Stopping collection or withdrawing additional context also deletes the projection from that project and invalidates prior comparison sessions. Ordinary snapshot and activity retention apply independently. Previously downloaded files are outside local deletion.

### Local API and reproduction

Both operations require local authentication and a selected trusted project. `POST /history/worktree` takes `capture: true` and `confirm: true`. On success the history summary has `comparable: true`. `POST /activity/worktrees` takes `peer` (another project ID), `subject` (the failed session ID) and `confirm: true`. Without a baseline the response contains eligible session IDs, runtime, gaps and last receipt time. Supply `baseline` and optionally `focus` to load the comparison. The client never supplies a filesystem path. Unrelated projects, changed checkouts and missing grants are refused. The ordinary investigation and comparison endpoints stay bound to one workspace.

The [Rust checks](../crates/agentbase-backend/tests/worktrees.rs) cover physical replacement, invalid pointers, unrelated projects, missing starts, grant changes and snapshot deletion. [HTTP tests](../scripts/test-worktrees.mjs) and [Chromium](../scripts/test-worktrees-browser.mjs) use synthetic Codex and Claude Code evidence, including a matching command category, a denied test, a changed instruction, a changed skill, an unchanged skill and changed permission rules. The browser also checks navigation, a downloaded summary, narrow layout and revocation.

For a supplemental Linux check, after building, run `node scripts/experiments/git-worktrees.mjs`. The [disposable fixture](../scripts/experiments/git-worktrees.mjs) creates a temporary empty repository and a linked branch with Git itself, using an isolated home and no hooks. Git 2.53.0 passed. The events remain synthetic.
