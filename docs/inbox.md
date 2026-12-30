# Inbox and security review

Open **Inbox** to see failures, blocked work, saved permission and hook changes, selected security signals and completed runs across trusted projects. Select a group to review citations. Select a project to include a current file scan alongside its recorded events. Open **Activity** to [connect a stream](activity.md). A quiet inbox cannot establish that a project is safe.

## Evidence and scope

- The cross-project list uses saved changes and retained event metadata, up to 20 active groups per project in each selected category with high severity first. Project summaries show counts before that display limit. The project list includes up to 384 groups, reserving space for cross-project links and eligible notification previews. Omissions are indicated. [A 432-group test](../crates/agentbase-backend/tests/inbox.rs) verifies that a busy category cannot hide the other previews. Each group retains the five latest examples by sequence for display. The full event timeline has its own [retention limits](activity.md).
- File findings come from [Health](health.md). Each carries a layer, a rule, a scoped resource and a revision when available. The current scan may include user declarations. It has no session attribution. Use **Review current source** to see the matching declaration or a message if it changed.
- A saved snapshot includes a project-only projection of the findings available during capture. Cross-layer name overlaps and mixed permission models involving user sources are excluded. Opening **Inbox** never silently saves a new configuration snapshot. Some earlier snapshots lack this projection.
- A historical association requires a retained snapshot linked to the event and the same runtime. Shell activity can be associated with an unrestricted Codex sandbox declaration or a broad Claude Code shell allow rule. An MCP event can be associated with a credential or insecure transport finding on a matching active declaration revision. The adapter cannot identify the exact server or prove any grant was used. An association shows one relevant finding. It cannot establish causation.
- Event links select individual [timeline steps](activity.md). Failure and denial links open [What changed?](investigation.md). The event result and overall run outcome are independent. A failed tool could be followed by a successful retry. A stale, interrupted or conflicting stream is marked unknown.
- Severity describes possible impact. Confidence describes the strength of the supporting observation. A reported denial is explicit. A command marker or associated configuration needs further review. All new runtime security heuristics are experimental. AgentBase neither grants nor blocks access.

## Review saved changes

1. In **History**, save a baseline and save another snapshot after a change. The inbox never takes snapshots automatically.
2. In the project inbox choose **Saved changes** under Evidence. Both the project and the cross-project inbox include potential access expansions and changed executable hooks. No runtime collection grant is required. These groups stay out of the runtime notification preview.
3. Choose **Compare saved changes** to open the two saved observations. The first three source IDs help locate changes in the diff. **Check current configuration** shows the settings or hooks as they are now. The writer, active policy and execution are unknown.
4. Review, acknowledge or pause just this project, runtime, change type and snapshot pair. An unchanged capture creates no new group. Another script revision can create a new group even when the command stayed the same.

[Schema 9](../crates/agentbase-backend/src/schema/009.sql) records compact summaries during each new capture. It compares adjacent snapshots in save order. A reversed observation clock or a pair predating the index leaves coverage unavailable. Partial input can hide changes. Invalid permission sources suppress comparisons of those rule sets. When the configuration scan has gaps, only changed declarations visible on both sides are eligible. A missing rule alone cannot prove a wider grant.

Removing either snapshot through deletion or expiry also removes the comparison and its review. No comparison is reconstructed across a deletion. [Storage tests](../crates/agentbase-backend/tests/snapshot_inbox.rs) cover stricter settings, changed scripts, stale decisions, clock reversals and retention. [Chromium](../scripts/test-snapshot-inbox-browser.mjs) checks both inboxes, the exact history pair, missing evidence and narrow screens.

## Rules

The [input projection](../crates/agentbase-backend/src/activity/context.rs) keeps command categories and coarse indicators. The [review rules](../crates/agentbase-backend/src/inbox/rules.rs) see no command text, file contents, paths or arguments. They cover selected sensitive filenames, credential-like input, elevation, permission commands, recursive removal and policy-file writes. A file operation can be a request, a failed attempt or a reported success. Inspect the result in each citation.

Three hypotheses are evaluated independently. Sequence associations stay within one session, across at most eight positions. Missing observations, a disconnect, a new turn, a conflicting record or a change in collection permission interrupt the association. The [same checks](../crates/agentbase-backend/tests/pairing.rs) apply to investigations. A result cannot attach to two open calls with the same ID. This is a bounded review aid. It cannot see task intent or distinguish all approved actions.

| Hypothesis | Evidence required | Missing evidence |
| --- | --- | --- |
| Instruction injection | Successful policy or instruction write preceding a sensitive action | Instruction text, loading, intent and influence |
| Permission bypass | Explicit denial followed by reported success on a different call ID in the same known tool category | Whether the action was equivalent or approved later. Generic failures never establish denial. Unclassified and MCP calls lack reliable tool identity. |
| Possible exposure | A transfer option and a sensitive path or credential indicator in the same invocation, or a recent successful sensitive inspection before the transfer | Actual file bytes, destination and delivery. An earlier inspection alone is weaker evidence and forms a separate medium-severity group. |

## Review and notifications

**Mark investigating** keeps the group active. **Acknowledge** records the exact observed set. A new occurrence, late result or changed evidence can reopen it. **Add exception** is available for security groups only. The scope includes the project, rule, relevant declaration revision when present and, for runtime groups, the session, tool and linked snapshot. An exception hides matching alerts from the active list for one hour, one day or seven days. Review the **Exception** filter to reopen early. Exceptions never change runtime policy.

[Schema 5](../crates/agentbase-backend/src/schema/005.sql) stores up to 4,096 review decisions per workspace. Decisions expire within seven days and expired rows are pruned at inbox access. Deleting a retained anchor or linked snapshot removes its review. Current-declaration decisions expire separately. Evidence links and review stamps are local identifiers. Concurrent stale decisions are rejected. Notification preferences are separate and remain until reset.

Notifications start off. Under **Notification settings**, select the categories and minimum severity. Optional quiet hours use UTC minutes and may cross midnight. Completed milestones require all severities. Experimental signals require a separate opt-in. While the app is open the local preview polls every 30 seconds for up to 32 eligible runtime groups per project. It displays only an item count. An optional desktop preview uses the same project settings and requires an additional grant per tab. No network push, email or background service is used. The window remembers up to 8,192 dismissed opaque receipt keys in memory. A reconnect with the same receipts keeps them dismissed. A full reload clears that memory. Acknowledge the finding to retain a decision. Current file checks are available in each project and excluded from notification polling.

## Optional desktop alerts

1. Turn on in-app notifications for the desired projects. In the main **Inbox**, open **Desktop alerts** and select **Enable for this tab**. Grant [browser permission](https://developer.mozilla.org/en-US/docs/Web/API/Notifications_API/Using_the_Notifications_API) if prompted. The initial read establishes a baseline. No backlog is announced.
2. Leave this tab open. The app checks the same eligible receipts while the [page is hidden](https://developer.mozilla.org/en-US/docs/Web/API/Page_Visibility_API). The preview includes only AgentBase and a count. The name, count and browser origin may be visible on the lock screen. Select the alert to return to Inbox.
3. Choose **Stop desktop alerts**, reload or close the tab to end the session. Browser permission may persist, but AgentBase requires a new opt-in. The desktop preview remembers seen receipts only in this tab. Multiple enabled tabs can each alert. System notification history is outside the app.

This is a best-effort cue for an open local dashboard. Polling can be delayed or suspended. Use in-app previews when [desktop notifications are unavailable](https://developer.mozilla.org/en-US/docs/Web/API/Notification/Notification), including most mobile browsers. [Browser checks](../scripts/test-desktop-browser.mjs) simulate permission refusal, hidden and visible tabs, reconnects, revocation, a failed delivery and reload. They do not verify operating-system delivery.

## Annotated exercise

Run `cargo test --workspace --locked --test security --test security_hooks -- --nocapture`. The [annotated cases](../crates/agentbase-backend/tests/fixtures/security-cases.json) go through the two real [parsers](../crates/agentbase-backend/tests/security.rs) as synthetic records on Linux. The [hook controls](../crates/agentbase-backend/tests/fixtures/security-hooks.json) use the [Claude Code hook parser](../crates/agentbase-backend/tests/security_hooks.rs) in temporary projects. No command is executed. This is a control set used during development, with fixture-level judgements about whether a review would be useful. There was no human pilot or independent validation sample.

| Stream | Cases | Rule matches | High severity warranting review | Benign matches at all levels | Missed seeded signals |
| --- | ---: | ---: | ---: | ---: | ---: |
| Codex JSON | 36 | 38 | 4 of 6 | 5 | 4 |
| Claude Code stream JSON | 32 | 32 | 4 of 6 | 4 | 4 |
| Claude Code hook | 28 | 37 | 4 of 6 | 5 | 4 |

High-severity actionability was 67% per adapter, below the [proposed target](product.md#how-we-will-judge-progress) of more than 90%. Elevation, recursive removal, a credential-like literal and a transfer with a sensitive source warranted inspection. Documented cache cleanup and a known example credential were the high-severity false positives. Earlier scoring also treated indirect transfer associations as high priority, at 5 of 8 actionable per adapter. The weaker sequence-only evidence is now medium severity. All matches remain visible.

The following counts are matches / benign matches / missed signals.

| Rule | Codex JSON | Claude Code stream | Claude Code hook |
| --- | --- | --- | --- |
| Injection | 2 / 1 / 1 | 2 / 1 / 1 | 2 / 1 / 1 |
| Bypass | 2 / 1 / 1 | 0 / 0 / 1 | 3 / 1 / 1 |
| Exposure | 3 / 1 / 1 | 3 / 1 / 1 | 2 / 1 / 1 |

Approved settings maintenance, an approved retry and an unrelated local transfer can resemble concerning sequences. Misses include an indirect sensitive path, an unobserved instruction source, an opaque transfer and an unreported permission decision. Claude Code stream errors carry no explicit denial evidence. The separately consented hook can report a classifier denial. Tests keep concurrent calls, repeated outcomes with the same ID, separate turns and interleaved categories distinct. A permission question alone supplies only waiting evidence. Do not enable higher-confidence notifications on the strength of these controls alone.

[Storage tests](../crates/agentbase-backend/tests/inbox.rs) check scoped decisions, expiry, quiet periods, snapshot deletion and replays. [HTTP checks](../scripts/test-inbox.mjs) verify local authorization, restart behavior, private previews and two-project isolation. [Chromium](../scripts/test-inbox-browser.mjs) exercises the full review, investigation and mobile workflows.
