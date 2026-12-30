# AgentBase delivery plan

Use this checklist with the [four-phase product roadmap](product.md). AgentBase is a new product. Phases 1–4 define its scope. Backward compatibility with SkillHub Local is not required, including its CLI, API, UI and data layout. Always protect user files and keep publishing separate. A checked box means the stated work has been verified. Include a test, reproducible exercise or review result when checking a box. Check the milestone separately.

**Start here.** Try the [workflow example](traces.md) and run the [local pilot](pilot.md). Additional [session context](activity.md#optional-session-context) is opt-in. The [profile workflow](profiles.md) is verified on Linux. The [settings map](settings.md) covers 18 integrations. Five have source evidence only. The [runtime experiment](runtime-experiment.md) supports a small [live view](activity.md) and [investigation preview](investigation.md). The [inbox exercise](inbox.md#annotated-exercise) recorded false alarms and missed cases. Validate on an independent sample before changing experimental status. Human pilots remain open.

## Phase 0 — Completed baseline

These checks describe the starting point. Reuse their fixtures when helpful. Further work on legacy behavior has low priority and does not gate any AgentBase milestone.

- [x] **0.1** Identify the starting release. SkillHub Local 0.2.21 at `2b856cf` has 18 agent definitions and focused harness tests in [scripts/test-harnesses.mjs](../scripts/test-harnesses.mjs).
- [x] **0.2** Document the product, four-phase checklist and [contributor instructions](../AGENTS.md) in the existing repository.
- [x] **0.3** Add a Rust workspace and a backend library with tests separating configuration, installation and session evidence.
- [x] **0.4** Build the existing app in a clean checkout. Run the harness regression checks and both TypeScript checks. Record the OS, versions and any existing failures.
  - Baseline on Ubuntu 26.04 x86_64, Node 22.24.0, npm 10.9.9, clean source archive of `2b856cf`. Both package typechecks and the production build passed. The first seven harness checks passed. Check eight failed before the remaining checks could run.
- [x] **0.4a** Resolve the existing DeepSeek staging failure at [test-harnesses.mjs line 168](../scripts/test-harnesses.mjs#L168). On Node 22.24.0 and 22.22.1, the [installer](../packages/backend/src/services/skill-operations.ts) reserves the target directory and the subsequent copy returns `EEXIST`. Preserve concurrent-install and existing-target protections. Rebuild and run the entire harness.
  - Reproduced on Node 22.24.0. Rebuilt and passed all 16 Linux harness checks, including a synchronized race, symlink refusal and cleanup after a broken copy.
- [x] **0.5** Inventory each integration against discovery, read, write, live tool query, activity, tracing and security signals. Publish the initial matrix with tested versions, evidence sources, consent requirements and unknowns.
  - [Coverage matrix](integrations.md) verified against all 18 definitions by [test-inventory.mjs](../scripts/test-inventory.mjs).
- [x] **0.6** Capture synthetic project and home fixtures for native and shared directories, overrides, symlinks, malformed input, duplicate paths and missing files. Add an explicit regression for shared configuration being mistaken for an installed or active agent.
  - [Shared fixtures](../scripts/lib/fixtures.mjs) and the inventory test pin legacy path matching. Rust tests in [lib.rs](../crates/agentbase-backend/src/lib.rs) keep installation and session status unknown.
- [x] **0.7** Record contracts for CLI startup, authentication, project selection, API errors and WebSocket events. Smoke-test skills, store, matrix, plugins, memories, instructions and MCP without real downloads or credentials.
  - [CLI contract tests](../scripts/test-contracts.mjs) and [Chromium workflows](../scripts/test-browser.mjs) passed against a temporary home. See the [contract](verification.md#source-cli-checks).
- [x] **0.8** Set up repeatable checks for Rust formatting, Clippy, tests, TypeScript and the regression harness. Document how to reproduce failures locally.
  - [Reproduction guide](verification.md) verified with `npm run verify` on Linux.
- [x] **Exit 0** Demonstrate the current workflows in isolated homes and keep their expected outputs available for Rust parity checks.
  - Isolated CLI and UI suites passed. [Expected scanner results](../scripts/test-inventory.mjs) and [test inputs](../scripts/lib/fixtures.mjs) are reusable for parity. No claims for other operating systems or real runtimes.

## Phase 1 — Complete context and configuration management

### Foundation and first working slice

- [x] **1.01** Define IDs and relationships for runtime integrations, projects, worktrees, resources, consumers, revisions and sessions. Demonstrate a single shared skill with two consuming agents.
  - [Typed identities](../crates/agentbase-backend/src/model.rs) pass the two-consumer, revision and session scope tests.
- [x] **1.02** Implement a registry with independent read, write, activity, trace and security capabilities. Generate the supported-feature matrix from tested declarations.
  - [Registry](../crates/agentbase-backend/src/registry.rs) compared with 18 fixture integrations and the generated [matrix](integrations.md) by `npm run verify:parity`.
- [x] **1.03** Port one read-only project skill scan to Rust. Compare the output with the legacy scanner on the same synthetic fixtures. Document differences.
  - [Parity test](../scripts/test-inventory.mjs) matched 42 attributions for 10 files on Linux. [Differences and limits](rust-backend.md#compatibility) include tighter symlink boundaries and explicit gaps.
- [x] **1.04** Select storage and transport after testing local queries, retention and restart recovery. Document schema migrations, workspace boundaries, API authentication and how to revert to Fastify.
  - [SQLite and pipe decision](rust-backend.md#local-storage-decision) verified by [history tests](../crates/agentbase-backend/tests/history.rs) and [local restart checks](../scripts/test-agentbase.mjs).
- [x] **1.05** Serve the first Rust inventory through an authenticated local API. Display it in the existing React project view. Test unauthorized requests, token handling, unavailable backends and the fallback path.
  - [HTTP tests](../scripts/test-agentbase.mjs) and [production project workflow](../scripts/test-project-browser.mjs) passed with disabled, unavailable and working workers on Linux.
- [x] **1.06** Store redacted, versioned snapshots with origin, scope, observation time, sensitivity and evidence references. Separate protected recovery data from searchable history. Test purge, secret omission and retention.
  - [Skill history](../crates/agentbase-backend/src/history.rs) contains only private metadata. [Storage tests](../crates/agentbase-backend/tests/history.rs) check omission before storage, purge, retention and restart. No recovery bytes enter SQLite.
- [x] **1.07** Compare revisions and show externally changed files, moved sources and affected consumers. Treat permission expansions as reviewable changes.
  - Skill changes, possible moves and affected consumers pass [snapshot comparisons](../crates/agentbase-backend/tests/history.rs) and the project workflow. The [project browser test](../scripts/test-project-browser.mjs) verifies review of possible Claude Code permission expansions. [Limits](settings.md) include patterns with different text and unobserved managed settings.
- [x] **1.08** Implement one reversible edit. Require trusted paths, diff preview, concurrent-change detection, protected backup and safe replacement. Test interrupted writes, symlink changes, rollback and edits made after backup.
  - [Linux settings writer](settings.md#edit-and-restore-on-linux) passed interrupted staging, parent and file swaps, concurrent modification, retention and exact rollback tests. [Browser checks](../scripts/test-project-browser.mjs) verified the complete review and recovery flow. [Project access](directories.md) now requires an independent directory preview. [Tests](../scripts/test-directories.mjs) verify that old lists, preferences, restarts and replaced folders cannot silently grant access.

### Early runtime experiment for Phase 3

- [x] **E.1** Select two candidates from Claude Code, Codex and OpenCode. Document versions, available official APIs, supported hooks, structured records and required permissions. Record what instrumentation changes for users.
  - [Source comparison](runtime-experiment.md#source-choices) covers Codex CLI 0.180.0 and Claude Code 2.1.358, structured streams, hook alternatives and runtime trust.
- [x] **E.2** Define a minimal versioned event with source ID, runtime, project, session, optional parent, sequence, source and receipt times, outcome and evidence reference. Sketch its OpenTelemetry mapping.
  - [Version 1](runtime-experiment.md#event-version-1) has typed identifiers, no free-form text, optional source time and an OpenTelemetry mapping.
- [x] **E.3** Run a successful task and a failed task outside AgentBase in each runtime. Capture only consented metadata. Compare detected sessions, state transitions, tool outcomes and configuration links against the known actions.
  - [Offline exercise](runtime-experiment.md#controlled-exercise) used installed CLI clients against scripted responses in a loopback-only namespace. Both success and failure matched exit codes. Codex command execution was blocked in the nested sandbox. Configuration use remains unknown.
- [x] **E.4** Repeat with concurrent worktrees, a delegated task if supported, a collector restart and an offline interval. Replay duplicates and out-of-order events. Document missing evidence and stale-state behavior.
  - Concurrent linked worktrees, interrupted pipe, collector restart, stale evidence, late evidence, duplicates and conflicts passed the [offline](runtime-experiment.md) and [storage](../crates/agentbase-backend/tests/activity.rs) checks. The installed Claude Code CLI [delegated a Read](runtime-experiment.md#hook-experiment) under scripted offline responses. Six linked child sessions across three repetitions had the expected tool outcomes. One optional runtime error delivery was intermittent. [Restart checks](../scripts/test-relationships.mjs) cover collection without the HTTP server.
- [x] **E.5** Produce a redacted fixture and evidence table per runtime. Select, replace or narrow each integration. If only one works, ship a clearly scoped preview and keep the two-runtime milestone open.
  - [Redacted records](../crates/agentbase-backend/tests/fixtures/runtime-events.json) and [evidence table](runtime-experiment.md#controlled-exercise) support two narrowly scoped, explicitly piped adapters. [Tests](../crates/agentbase-backend/tests/activity.rs) recovered all eight controlled outcomes.

### 1.1 Hooks

- [x] **1.11** Parse hook sources, triggers, conditions, commands, script paths and working directories without running them. Show missing targets and unrecognized syntax.
  - [Hook inspection](hooks.md) on Claude Code settings and standalone Codex hooks reports literal script references, conditions, missing files and gaps. [Passive tests](../crates/agentbase-backend/tests/hooks.rs) verify commands and private inputs stay inactive.
- [x] **1.12** Support previewed create, edit, enable, disable and remove operations where supported. Test round trips, unknown keys, rollback and shared scope.
  - [Linux tests](../crates/agentbase-backend/tests/hooks.rs) and [Chromium](../scripts/test-project-browser.mjs) verify scoped Claude Code command creation, editing, removal, the supported file-level switch, shared scope warnings, stale script refusal and exact rollback. Codex is read-only.

### 1.2 Unified settings

- [x] **1.21** Map global, project and local sources per integration. Test precedence, overrides, unsupported values and conflicts. Explain each winning value or mark it unknown.
  - [Claude Code settings](settings.md) cover three file layers, three booleans and permission lists. [Codex](settings.md#codex-toml) covers six fields across user and project configuration, including CODEX_HOME, malformed overrides and mixed permission models. The [read-only map](settings.md#additional-read-only-integrations) covers eleven more sets of declarations and five integrations with source evidence only. [Tests](../crates/agentbase-backend/tests/layers.rs) cover all registry IDs, overrides, ties, malformed layers and private values. [Chromium](../scripts/test-layers-browser.mjs) verifies three-level Copilot precedence, unknown Zed overrides and source-only limits.
- [x] **1.22** Add structured viewing and editing for supported formats. Preserve comments and unknown fields. Refuse lossy edits and show why.
  - Three [Claude Code settings](settings.md) in existing project JSON and JSON with comments. [Edit tests](../crates/agentbase-backend/tests/edits.rs) verify preserved bytes, rejection of ambiguous values and safe restore on Linux. [Codex TOML](settings.md#codex-toml) scalar replacements, competing edits and restore passed Rust and browser tests. Other formats remain read-only.
- [x] **1.23** Cover the remaining AgentBase resource families with tested discovery, source attribution and clear support boundaries. Give each editable resource a single writer and a tested recovery path.
  - The [project context scan](context.md) adds instruction, rule, memory metadata and plugin candidates. [Fixtures](../scripts/test-context.mjs) exercise nine documents and five plugin caches. [Health](health.md) covers MCP declarations. Only supported [settings](settings.md) and [hooks](hooks.md) are editable in the AgentBase project workflow, through the [tested Linux writer](../crates/agentbase-backend/tests/edits.rs). Legacy library operations are separate.

### 1.3 Configuration health and recovery

- [x] **1.31** Check missing dependencies, broken references, duplicate skills and conflicting rules. Label possible natural-language conflicts as hypotheses.
  - The [health tests](../crates/agentbase-backend/tests/health.rs) cover missing scripts, dangling links, duplicate files, shared aliases, competing rule policies and literal opposing instructions. The last check is a [limited hypothesis](health.md).
- [x] **1.32** Add history, diff, preview and restoration to each writable family. Exercise conflict resolution when the file has changed since capture.
  - The [recovery exercise](settings.md#seeded-recovery-exercise) and [three-way undo tests](../crates/agentbase-backend/tests/edits.rs) verify preview, protected history, exact restore and preservation of unrelated edits to Claude Code JSON, hooks and Codex TOML. Same-field conflicts remain blocked.
- [x] **1.33** Verify recovery across interrupted multi-file updates. Show exactly which files changed, which were restored and which still need attention.
  - [Eight change set tests](../crates/agentbase-backend/src/edits/batch/tests.rs) simulated interruption and failure after each of three replacements, reopened the record and checked exact restoration or an explicit conflict. [API](../scripts/test-changes.mjs) and [browser](../scripts/test-changes-browser.mjs) checks cover partial recovery and protected record deletion. Power loss remains unverified.

### 1.4 Capability and permission intelligence

- [x] **1.41** Compare filesystem scope, network, shell approval policy, tool access, hooks and authentication methods by project and runtime. Link to sources and distinguish configured, available, loaded, invoked, completed, inferred and unknown.
  - The [Health tab](health.md) compares selected Claude Code and Codex declarations within or [across projects](health.md#compare-projects). [Two-project checks](../scripts/test-access-browser.mjs) verified partial coverage and scoped links. [Browser checks](../scripts/test-project-browser.mjs) cover unknowns, source navigation and tool authentication hints. Runtime use needs independent evidence.
- [x] **1.42** Flag exposed credential patterns, insecure MCP settings, executable hook changes and expanded permissions. Ensure values never appear in findings, logs or exports.
  - [Classification and history tests](../crates/agentbase-backend/tests/health.rs) cover inline values, remote cleartext, changed commands and scripts and potential permission expansions. The [authenticated API](../scripts/test-agentbase.mjs) and browser keep fixture values out of results. No raw finding export is enabled.
- [x] **1.43** Record skill and plugin source, pinned revision, dependencies and integrity evidence. Distinguish a missing origin from a confirmed mismatch.
  - The [Context review](context.md) shows origin, selected dependencies, lockfile status and private pins. [Digest vectors](../crates/agentbase-backend/src/context/digest.rs), [API checks](../scripts/test-context.mjs) and [Chromium](../scripts/test-context-browser.mjs) verified independent comparisons, stale confirmations and removal on Linux.
- [x] **1.44** Separate passive inspection from live queries. Test that scans and previews never launch a process or contact a server. Require consent for active MCP discovery and identify AgentBase-originated activity.
  - [Authenticated host and SDK tests](../scripts/test-mcp.mjs) and [mobile checks](../scripts/test-mcp-browser.mjs) verify silent passive scans and previews, single-use consent, changed targets, AgentBase attribution and independent OAuth. [Live connections](mcp.md) are mocked. Windows command transport is disabled.
- [x] **Exit 1** In a seeded project, explain an effective permission, locate its source, preview a change and restore it. Report discovery and diagnosis times. Pass every supported rollback fixture.
  - [Seeded Linux exercise](settings.md#seeded-recovery-exercise) verified file-level workspace network access, overriding source, impact preview and exact recovery. One scripted run took 543 ms for discovery, 677 ms for diagnosis and 1,998 ms through recovery. All [single](../crates/agentbase-backend/tests/edits.rs) and [multi-file](../crates/agentbase-backend/src/edits/batch/tests.rs) rollback fixtures passed. Runtime enforcement and human timings were outside this exercise.

## Phase 2 — Reusable configurations and portability

### 2.1 Profiles

- [x] **2.11** Define a versioned profile manifest for user-selected skills, instructions, hooks, MCP declarations and settings. Include source revisions, dependencies and local bindings.
  - [Schema 1](profiles.md) and [round-trip tests](../crates/agentbase-backend/tests/profiles.rs) cover five resource families, typed settings and dependency checks. [Local assignments](../crates/agentbase-backend/src/profiles/sync/tracking.rs) store bindings outside the shared manifest.
- [x] **2.12** Create, name, edit and assign profiles to projects and agents. Support per-target overrides and an empty profile built from scratch.
  - [Browser exercise](../scripts/test-profiles-browser.mjs) creates an empty profile, adds dependencies, edits the name, overrides the Codex switch and pins an older release to the project.
- [x] **2.13** Produce a per-target compatibility report. Explain unsupported features, missing dependencies, path mappings and permission expansions before application.
  - [HTTP checks](../scripts/test-profiles.mjs) cover unsupported agents, a missing local binding, dependent rows blocked by a changed script and two potential access expansions. [Review UI](../packages/frontend/src/components/profiles/ResolveRow.tsx) explains the per-agent settings and local paths.

### 2.2 Compare and synchronize

- [x] **2.21** Compare desired and actual resources, including edits made outside AgentBase. Show adds, changes, removals, conflicts and shared consumers.
  - The [two-home exercise](../scripts/test-profiles.mjs) checks additions, changes, removals, consumers of a shared skill, conflicts and script edits made after assignment.
- [x] **2.22** Resolve each conflict with keep, replace, map or skip. Preview a dry run with no writes, network access or executable activation.
  - [Chromium](../scripts/test-profiles-browser.mjs) tests dry runs, local references, exceptions and stale confirmations. The [HTTP test](../scripts/test-profiles.mjs) verifies unchanged file contents during review, with mocked external calls and an inert script.
- [x] **2.23** Apply approved changes with revision checks and recovery. Verify an unchanged second application has an empty diff. Simulate partial failure and restore the prior version.
  - The [two-home exercise](../scripts/test-profiles.mjs) verifies stale confirmation refusal, three-file synchronization and an empty second application. The [injected failure test](../crates/agentbase-backend/src/edits/batch/tests.rs) restores all files and the prior assignment after a second-file failure.
- [x] **2.24** Track profile revisions and drift over time. Let users compare versions and revert a selected assignment without undoing unrelated local edits.
  - [Version and drift checks](../scripts/test-profiles.mjs) verify immutable releases, explicitly recorded drift, assignment isolation and a revert preserving a later TOML edit. Rollback covers the latest assignment. Older file changes retain their independent recovery records.

### 2.3 Sharing and portability

- [x] **2.31** Export deterministic, Git-friendly manifests. Test round trips and reject embedded credentials, private history, unsafe paths and unsupported schema versions.
  - [Manifest tests](../crates/agentbase-backend/tests/profiles.rs) cover stable ordering, round trips, unknown keys, unsafe names, credential patterns and invalid schemas. The HTTP test checks the document for private fixture material. Review labels before sharing.
- [x] **2.32** Import on a clean machine or isolated second home. Resolve machine-specific bindings, explain unmapped resources and review executable content before enabling it.
  - [Two isolated homes](../scripts/test-profiles.mjs) reproduce the export using a renamed local skill. [Browser review](../scripts/test-profiles-browser.mjs) checks missing resources, mapped handlers and confirmation before reenabling local code. Executable content stays on the destination machine.
- [x] **2.33** Support team and community collections with origin, revision pinning, trust review and explicit update previews. Test a changed upstream dependency.
  - [Team and community fixtures](../crates/agentbase-backend/tests/profiles.rs) verify the release chain, origin and changed dependency. [Chromium](../scripts/test-profiles-browser.mjs) shows both dependency digests, unverified identity and an assignment pinned to the earlier version. File-based sharing only.
- [x] **Exit 2** Reproduce a profile across two environments and a compatible second agent. Verify exceptions, repeatability, rollback and absence of secrets in the shared files.
  - [Linux exercise](profiles.md) passed via the API and browser suites with two isolated homes, Claude Code and Codex declarations, three settings files and five resource families. Recorded exceptions, deterministic export, stale mapping refusal, empty repeat and selective rollback passed. Resource references require local provision. No runtime loading claim.

## Phase 3 — Agent observability and security

Use E.1–E.5 as input. Apply consent, redaction, access controls and retention before collecting real session data. Advance one working investigation across stages before expanding coverage.

### 3A · Runtime discovery and live visibility

- [x] **3A.1** Implement two validated adapters with opt-in setup and documented visibility limits. Observe sessions launched outside AgentBase.
  - Explicit [local pipe setup](activity.md) for single-run Codex and Claude Code output, checked with [offline fixtures](runtime-experiment.md) and two independent reader processes in [test-activity.mjs](../scripts/test-activity.mjs).
- [x] **3A.2** Correlate session IDs with projects, environments, worktrees, branches, processes and verified parents. Keep ambiguous matches unresolved.
  - [Origin tests](../crates/agentbase-backend/tests/origin.rs) check a selected Linux process and its environment, branch fingerprints, same-parent linked worktrees and unresolved mismatches. [Browser](../scripts/test-relationships-browser.mjs) and [API](../scripts/test-relationships.mjs) checks verify synthetic provider parent links and missing evidence. The framework cannot authenticate a user-supplied stream.
- [x] **3A.3** Track running, idle, waiting, completed, failed and unknown states. Show last evidence time, disconnection and recovery. Test process reuse and concurrent sessions.
  - [Status tests](../crates/agentbase-backend/tests/origin.rs) cover explicit idle and waiting signals, stale states, revocation and recovery. Linux PID reuse and boot changes have synthetic controls. Two worktrees and concurrent deliveries passed [API checks](../scripts/test-relationships.mjs). The [hook experiment](runtime-experiment.md#hook-experiment) verifies starts and Read outcomes. Notification types and [permission questions](activity.md#claude-code-hook-input) still have synthetic coverage only.
- [x] **3A.4** Build an activity-first home view with active sessions, attention items, recent events, errors and links to configuration. Preserve historical session records under the selected retention policy.
  - [Activity home](../packages/frontend/src/components/activity/ActivityHome.tsx) and [project timeline](../packages/frontend/src/components/activity/ProjectActivity.tsx) passed the [browser suite](../scripts/test-activity-browser.mjs), including a service outage during a running session. [Independent filters](../scripts/test-overview-browser.mjs) keep older active sessions and recoverable errors visible and link to selected actions and project configuration.
- [x] **Check 3A** Measure known launches detected per adapter, missed and duplicate sessions and incorrect statuses. Exercise the dashboard during a collector outage.
  - 4/4 Codex and 4/4 Claude Code starts, zero misses, duplicate sessions or incorrect terminal statuses in the [controlled exercise](runtime-experiment.md). The browser suite covers disconnect, replay, a failed tool, restored visibility and scoped deletion. No interactive coverage claim.

### 3B · Events and execution timelines

- [x] **3B.1** Normalize tool calls, commands, outcomes, errors, workspace changes and lifecycle events. Preserve safe source-specific fields, evidence quality, IDs and timestamps.
  - [Stream projection](../crates/agentbase-backend/src/activity/adapter.rs) retains lifecycle, tool categories, invocation and result evidence, observed command status, file change and error signals. Only selected CLI events are supported. Raw text stays outside storage.
- [x] **3B.2** Handle late, duplicated, missing and out-of-order events, restarts and bounded storage. Test replay, schema upgrades, retention expiry and deletion.
  - [Storage checks](../crates/agentbase-backend/tests/activity.rs) verify schema upgrade, restarts, atomic consent checks, duplicate and conflicting events, delayed evidence, 2,048-event and seven-day bounds and scoped deletion.
- [x] **3B.3** Link snapshots to sessions with observation time and confirmed-use evidence where available. Test a settings change halfway through a run.
  - [Integration check](../scripts/test-activity.mjs) changes a permission halfway through a run. Earlier and later events link to different saved observations. Actual loading remains unknown.
- [x] **3B.4** Add searchable timelines with filters for project, runtime, session, time, tool and outcome. Inspect individual steps and available durations, tokens and costs.
  - [Activity browser checks](../scripts/test-activity-browser.mjs) exercise project, runtime, session, time, tool, outcome and text filters and event details. [Adapter tests](../crates/agentbase-backend/tests/activity.rs) verify numeric usage and cost projection.
- [x] **Check 3B** Find a seeded failed tool call, explain missing intervals and verify the redacted timeline remains consistent after restart.
  - The browser exercise finds the failed Codex shell event and its linked snapshot after reader restart. An interrupted capture exposes a gap and a complete replay fills it. The API and SQLite tests check redaction and duplicate suppression.

### 3C · Security monitoring

- [x] **3C.1** Combine Phase 1 findings with runtime events. Scope findings to affected agents, executions, configuration revisions and projects.
  - [Retained findings](inbox.md#evidence-and-scope) require a session event, linked project snapshot, matching runtime and applicable declaration. [Tests](../crates/agentbase-backend/tests/inbox.rs) check unrelated and deleted evidence. Current scans have no session attribution. [Snapshot changes](inbox.md#review-saved-changes) have their own scoped review. [Browser tests](../scripts/test-snapshot-inbox-browser.mjs) verify the exact pair and unavailable evidence after deletion.
- [x] **3C.2** Test rules for suspicious commands, tool use, sensitive file access, privilege changes, denied actions and possible data exposure using synthetic positive and negative fixtures.
  - [Synthetic controls](../crates/agentbase-backend/tests/security.rs) pass through the two stream adapters. They exercise privilege, file, command, tool and transfer indicators including benign lookalikes. Only Codex supplies an explicit denial in these streams. The [hook sample](../crates/agentbase-backend/tests/security_hooks.rs) checks explicit denials, permission questions, concurrent calls and uncertain outcomes.
- [x] **3C.3** Show severity, confidence, redacted evidence, possible impact, limitations and a response. Add acknowledgement, investigation, grouped duplicates and scoped policy exceptions.
  - [Browser review](../scripts/test-inbox-browser.mjs) covers grouped evidence, impact, response, investigation links, acknowledgement and time-bound exceptions. [Store checks](../crates/agentbase-backend/tests/inbox.rs) verify stale decisions, changed evidence and expiry.
- [x] **3C.4** Evaluate injection, bypass and exfiltration hypotheses separately. Record false positives and missed seeded cases. Keep unvalidated rules experimental.
  - [Annotated results by hypothesis](inbox.md#annotated-exercise) include benign matches and missed cases. All heuristics remain experimental. Notifications require explicit opt-in.
- [x] **Check 3C** Review an annotated sample of high-severity alerts and report actionability, sample size, missed cases and coverage per integration.
  - [Development review](inbox.md#annotated-exercise) of 36 Codex stream, 32 Claude Code stream and 28 Claude Code hook controls found 4 of 6 high-severity matches actionable per stream (67%, below target). Four seeded signals were missed per adapter. Independent pilot validation remains open.

### 3D · Investigation and root-cause analysis

- [x] **3D.1** Compare a failed execution with a selected successful baseline. Show configuration, permission, context, command and outcome differences with source links.
  - [What changed?](investigation.md) compares a selected failed event with a completed session in the same workspace or [linked Git checkouts](investigation.md#compare-linked-worktrees-on-linux). [Cross-checkout tests](../scripts/test-worktrees-browser.mjs) verified both grants, scoped links and revocation. [Chromium](../scripts/test-investigation-browser.mjs) verified command category, configuration, skill, policy and result differences and links. Command text and task identity remain unknown.
- [x] **3D.2** Reconstruct steps leading to failure, including verified dependent sessions. Mark inferred links, missing events and alternative explanations.
  - [Reconstruction tests](../crates/agentbase-backend/tests/investigation.rs) cover missing evidence, invocation links, a synthetic recorded parent, competing outcomes, step-specific snapshots and an unrelated settings change. [Invocation checks](../crates/agentbase-backend/tests/pairing.rs) cover interleaving, duplicated IDs, changed grants, missing records and mismatched tools. The two CLI adapters supply no verified delegation.
- [x] **3D.3** Generate a redacted investigation summary with citations to local evidence, affected tasks and unresolved questions. Verify every factual statement against the fixture.
  - The [redacted report fixture](../crates/agentbase-backend/tests/fixtures/investigation.txt) passed complete text comparison. The browser verifies matching preview and download, selected event citations, configuration values, privacy and deleted evidence. Affected work is identified by scoped sessions.
- [ ] **Check 3D** Time users locating a failure and explaining what changed. Include a control case where the configuration difference is unrelated to the failure.
  - [Scripted timings](investigation.md#verified-scope) and unrelated-change control verified. The [local exercise](pilot.md#tasks) randomizes case order. User timing and diagnosis accuracy remain unmeasured.

### 3E · Operational awareness

- [x] **3E.1** Build an inbox for failures, blocked work, security findings and selected milestones. Group related alerts and retain links back to evidence.
  - [Inbox](inbox.md) groups project and cross-project records by evidence and includes local event, declaration and investigation links. [Chromium](../scripts/test-inbox-browser.mjs) verifies filters, priorities, failures, blocked work, completion and outages. [Busy-project controls](../scripts/test-overview-browser.mjs) check that a full page of security findings leaves blocked and failed work reachable.
- [x] **3E.2** Add project health summaries, thresholds, acknowledgement, quiet periods and notification preferences. Test deduplication after reconnect and privacy of notification previews.
  - [HTTP tests](../scripts/test-inbox.mjs) verify scoped summaries, thresholds, replay, restart and privacy. Storage checks cover quiet hours. The browser checks dismissal across reconnects. Optional [desktop counts](inbox.md#optional-desktop-alerts) require an explicit grant per open tab. [Browser simulations](../scripts/test-desktop-browser.mjs) cover denial, privacy, background checks, disconnect and revocation. System delivery is unverified.
- [ ] **Exit 3** Run the [pilot exercises](product.md#how-we-will-judge-progress). Verify users can identify active agents, actions, context, failures, potential risks and affected tasks. Report monitoring-only return use separately from setup.
  - The [facilitator worksheet](pilot.md) and [aggregate follow-up](pilot.md#following-week) are ready. [Scoring tests](../scripts/test-pilot.mjs) verify skipped tasks, misses, assistance, practice exclusions and denominators. No human results yet.

## Phase 4 — Advanced multi-agent observability

### 4.1 Relationships and delegation

- [x] **4.11** Define trace, task, attempt, parent, handoff and dependency identifiers across runtimes. Test retries, concurrent branches, missing parents and clock skew.
  - The [v1 identity contract](trace-format.md) and [Rust suite](../crates/agentbase-backend/tests/traces.rs) cover namespace isolation, distinct attempts, concurrent branches, cyclic or missing parents and skew. Source names never identify recipients. [Incremental HTTP checks](../scripts/test-traces.mjs) show how a later conflicting handoff withdraws earlier attribution on preview and save.
- [x] **4.12** Build a graph and linked timeline for verified delegation, instrumented messages and handoffs. Display inferred links separately and allow unresolved spans.
  - [Chromium](../scripts/test-traces-browser.mjs) verified shared selection between map, evidence and timeline, inferred link visibility, recorded transfers, unresolved delivery and the narrow layout. Search by audit citation and [follow work paths](traces.md#follow-a-step) without renumbering steps. Tests reach step 192 of a deep trace at 390 px.
- [x] **4.13** Follow a task through two orchestration ecosystems using synthetic traces. Verify an uninstrumented handoff leaves a visible gap.
  - Follow the [synthetic workflow](traces.md) from an Agents SDK handoff to a LangSmith run, two failed tests and a reviewer. A second handoff still has a visible missing recipient even when its proposed link is shown.

### 4.2 System analysis

- [x] **4.21** Detect stalls, repeated failures, redundant tool calls and coordination bottlenecks. Include an expected retry and a legitimately slow task as controls.
  - [Diagnostic controls](../crates/agentbase-backend/tests/traces.rs) distinguish slow work from stalls, expected retries from repeated failure, repeated operations from replay and measured waiting from an apparent gap.
- [x] **4.22** Aggregate duration, tool usage, resources and cost without double-counting parallel or nested work. Label incomplete totals and distinguish elapsed time from summed work.
  - The [12-span fixture](../packages/frontend/src/lib/examples/workflow.json) yields 10,000 ms elapsed, 14,900 ms summed work and 400 tokens after nested reports. [Tests](../crates/agentbase-backend/tests/traces.rs) cover duplicated and conflicting amounts, zero, missing metrics, partial totals and child intervals without a timed parent. For 128 interval combinations, uncovered time plus the union matched elapsed time. The [timeline test](../scripts/test-traces-browser.mjs) follows the spans on both sides of a gap and checks the audit offsets.

### 4.3 System security

- [x] **4.31** Compare granted capabilities and observed use across handoffs. Flag unexpected expansions and risky delegation with links to the underlying evidence.
  - The [handoff review](trace-format.md#reading-the-analysis) and [tests](../crates/agentbase-backend/tests/traces.rs) verify unexpected network use, unused added access, missing evidence and expected grants. Select either endpoint for its source.
- [x] **4.32** Correlate findings into incidents and trace affected downstream work. Test investigation across partial traces and produce a redacted audit record.
  - [Security and audit tests](../crates/agentbase-backend/tests/traces.rs) cover incomplete paths, unrelated signals, grouped findings and downstream work. The browser verifies the redacted download matches the local preview.

### 4.4 Open integrations and team deployment

- [x] **4.41** Document versioned ingestion and query APIs, authentication, third-party security events, replay behavior and OpenTelemetry mappings. Publish synthetic conformance fixtures.
  - The [local API](traces.md#local-http-api-v1) and [v1 reference](trace-format.md) include example files, supplemental security events and OTLP mappings. [HTTP tests](../scripts/test-traces.mjs) cover authentication, replay and incremental imports.
- [x] **4.42** Validate a second independent integration against the contract. Test schema evolution and graceful handling of unknown fields.
  - [Agents SDK, LangSmith and OTLP projections](trace-format.md#sources) passed the [synthetic conformance suite](../crates/agentbase-backend/tests/traces.rs) including additive fields, unsupported versions and trace ID mismatch. This covers file formats only.
- [x] **4.43** Before shared deployment, define identity, project isolation, authorization, administrative ownership, audit access and retention choices. Test cross-project denial, export, deletion and recovery.
  - [Access boundaries](traces.md#access-boundaries) define the local owner and proposed shared roles. Local [HTTP](../scripts/test-traces.mjs), [storage](../crates/agentbase-backend/tests/trace_store.rs) and [browser](../scripts/test-traces-browser.mjs) checks cover project denial, audit export, expiry, deletion and reimport. The browser also verifies concurrent edits, stale deletion and response loss after a committed import. Shared deployment is unimplemented.
- [ ] **Exit 4** Have a team reconstruct a cross-runtime failure and a delegation-related incident in two orchestration ecosystems. Confirm the evidence, unknowns and access boundaries without AgentBase controlling execution.
  - [Chromium](../scripts/test-pilot-browser.mjs) opened the team exercise with synthetic evidence in a disposable workspace. A team still needs to run it and assess coverage.

## Release review

For each milestone record the tested versions, fixture or pilot size, results, known gaps and next decision. Compare outcomes with the [proposed targets](product.md#how-we-will-judge-progress). Revisit priorities after the first investigation preview. Verify naming, packages and distribution separately before changing the published CLI.
