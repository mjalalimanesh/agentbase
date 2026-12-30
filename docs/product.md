# AgentBase

*Understand your agents. From context to execution.*

AgentBase is a local-first application for developers who use several AI coding agents across projects. Its promise is simple. **See what your agents can do, what they did, and what changed.**

Bring your own agents. Keep launching them from the terminal, editor or orchestrator you already use. AgentBase connects evidence from those runtimes with the configuration on your machine. When a session fails or does something surprising, you should be able to investigate it in one place.

AgentBase is a new product. There is no requirement to maintain backward compatibility with SkillHub Local. Reuse useful code and fixtures, and design the workflows, interfaces and storage around AgentBase. Always protect existing user data. The [delivery plan](plan.md) tracks implementation. The current [source build](../README.md#run-agentbase) includes a Rust worker, project inventory, reversible settings, local history and opt-in [activity streams](activity.md).

**Roadmap navigation** · [Foundation](#phase-0--skillhub-local-foundation) · [1. Configuration](#phase-1--complete-context-and-configuration-management) · [2. Portability](#phase-2--reusable-configurations-and-portability) · [3. Observability and security](#phase-3--agent-observability-and-security) · [4. Multi-agent observability](#phase-4--advanced-multi-agent-observability)

## The first problem to solve

You ran a migration yesterday and it worked. Today a second agent ran it in another worktree and failed. You have two terminals, a changed permissions file and a dozen possible sources of instructions. Where do you start?

In AgentBase, open the failed session, select the last successful run of the same task and choose **What changed?** An illustrative result might look like this.

| Evidence | Previous run | Failed run |
| --- | --- | --- |
| Project and worktree | payments / main | payments / migration |
| Project instructions | Revision 12 | Revision 13 |
| Database connector | Configured | Configured |
| Shell approval policy | Ask | Deny |
| Migration command | Completed with exit 0 | Runtime reported a policy denial |
| Database tool use | Observed | Unknown, tool events unavailable |

The denial explains why the command stopped. The policy change is a lead. A snapshot taken after launch cannot establish which revision the agent read. Show the event, its source and the timing of the snapshot before suggesting a cause. Let the developer inspect a diff, preview a repair and verify the next run.

The [investigation preview](investigation.md) compares retained events and saved snapshots within one workspace or across [linked worktrees on Linux](investigation.md#compare-linked-worktrees-on-linux) with explicit consent. It distinguishes observed outcomes, inferred matches and unanswered questions. Choose the baseline yourself. Matching command categories alone cannot establish the same task.

## Who it serves

| Audience | Job | When to expand |
| --- | --- | --- |
| Developers using multiple coding agents | Understand a project, supervise sessions and debug surprises locally | First customer |
| Engineering teams | Reproduce environments and investigate shared workflows | After individuals repeatedly use history and comparison |
| Security and platform teams | Review access, investigate incidents and establish audit trails | After coverage, privacy and finding quality are demonstrated |

Team operation is a separate product decision. Before sharing telemetry, design identity, access controls, project isolation, deployment, administrative ownership, retention and deletion. A developer sharing a profile should never implicitly share their session history.

## Three pillars

### Configure

Start with a project and show its skills, memories, instructions, plugins, hooks, Model Context Protocol (MCP) servers and settings. Explain which global, project and local sources apply. Show precedence when the runtime's rules are known. Surface conflicts, unsupported syntax, duplicate resources, missing dependencies and broken references.

Make permissions a first-class view. [Project health](health.md) compares configured filesystem scope, network access, shell approval rules, tools, hooks and authentication methods for the first two runtimes. Each entry links to an origin. Flag expansions in access. Show credential references without their values. Distinguish a declared setting from a runtime-confirmed effective permission.

The [Context view](context.md) shows selected instruction sources, memory metadata, skill and plugin origins, dependencies and integrity checks. Preview edits and their effects on other consumers of shared files. Keep versioned history, detect concurrent changes, and support recovery. Use [Profiles](profiles.md) to compose settings and references, preview compatibility, resolve drift and transfer a reviewed manifest between projects, machines and teammates.

### Observe

Make the home screen useful while agents are working. A developer should see which sessions need attention, where they are running and how fresh the evidence is. Keep project configuration one click away. Here is an example with fictional data.

| Session | Project | Last known state | Most recent evidence |
| --- | --- | --- | --- |
| Claude Code · 41 | payments | Running | Edited four files, 8s ago |
| Codex · 52 | dashboard | Waiting for approval | Shell request, 1m ago |
| OpenCode · 63 | infra | Unknown | Collector disconnected, 6m ago |

Put failures, blocked sessions and meaningful permission changes above routine activity. Open a session for a searchable timeline of observed tool calls, outcomes, errors, commands, file changes and available duration, token and cost data. Show the branch, worktree, process and parent session when verified. Keep missing measurements distinct from zero.

Historical investigations should connect events with the configuration version observed at the time. Let developers compare runs, inspect individual steps, follow verified handoffs and export a redacted summary that cites the underlying evidence. Group related notifications in an inbox with per-project thresholds, acknowledgement and optional summaries.

### Secure

Begin with specific observations a developer can check. An example finding might read “A new project hook runs a script before shell commands. It was added by yesterday's profile import.” Link to the redacted diff, show which projects inherit the hook and offer a review action. Only describe execution when there is runtime evidence.

| Stage | Findings to evaluate |
| --- | --- |
| Configuration | Exposed credential patterns, expanded permissions, unsafe MCP settings, new executable hooks, changed security settings |
| Supply chain | Skill and plugin origin, source revisions, changed dependencies, unverified downloads and integrity mismatches where a trusted reference exists |
| Runtime | Unexpected tool use, permission changes, denied operations, sensitive file access and possible data exposure where instrumented |
| Research | Possible prompt injection, exfiltration, control bypass or harmful delegation across agents |

Keep impact and confidence separate. Include evidence, scope, limitations and a practical response. Allow review, acknowledgement and narrowly scoped exceptions. Evaluate higher-uncertainty rules against reviewed examples before enabling them. Missing provenance alone does not establish malicious intent.

Detection and alerting come first. Blocking actions, sandboxing and enforcement require a separate design and runtime support.

## What AgentBase can truthfully say

A runtime integration declares independent capabilities for discovery, configuration reads and writes, activity, tracing and security evidence. Publish a matrix by runtime and tested version. A working parser tells us nothing about the availability of a live event stream.

| Label | Required basis |
| --- | --- |
| Configured | A declaration was found at a specific source and scope |
| Available | Evidence shows that this runtime can access the resource |
| Loaded | The runtime confirms loading that resource or revision |
| Invoked | A call or action was observed |
| Completed | An outcome was observed, including failure or denial |
| Inferred | A hypothesis with supporting evidence and limitations |
| Unknown | Evidence is missing, stale, ambiguous or outside coverage |

These are independent claims. Never fill in missing steps. Similarly, a configuration directory, an installed executable and a live session are separate observations. Shared directories can serve multiple agents. A session that stops reporting may have lost its connection.

**Inspection must be passive by default.** Reading an MCP declaration is different from listing live tools. The latter can launch a local program or contact a service. Explain the action and obtain consent before doing it. Keep events from AgentBase's own probes distinguishable from an agent's actions.

## Full product roadmap

Phase numbers describe the four product outcomes. They are independent of release numbers. Phase 3 is the main long-term investment. We will test its hardest assumptions during Phase 1 and can ship useful previews before all of Phase 2 is complete.

### Phase 0 — SkillHub Local foundation

SkillHub Local 0.2.21 has 18 agent definitions, including Pi and DeepSeek Harness. The React and Fastify app already manages global and project resources, project directories, skill discovery, editing, installation, updates and removal, the store, cross-agent copies and symlinks, a compatibility matrix, instructions, memories, plugins and MCP discovery. It supports live MCP tool queries and authentication for supported servers. Coverage differs by agent. Its WebSocket feed reports application operations.

Phase 0 is complete. The starting inventory and isolated fixtures are reference material. Spend new effort on configuration, portability and observability. Skip additional legacy parity work unless it directly supports those outcomes.

**Milestone.** A reproducible baseline of the inherited code is available for focused tests.

### Phase 1 — Complete context and configuration management

**1.1 Hooks.** Discover triggers, match conditions, commands, scripts, working directories and execution scope. Explain when a hook could run. Support creation, editing, enablement, disabling and removal where the runtime supports it. Preview changes, warn about invalid references and keep inspection free of execution.

**1.2 Unified settings.** Provide structured views for supported formats and a safe fallback for unsupported content. Show global, project and local overrides, precedence, conflicts and the source of each effective value. Preserve comments, formatting and unknown keys during supported edits. Keep ambiguous configurations read-only.

**1.3 Health, history and recovery.** Check dependencies, duplicate skills, broken paths and conflicting rules. Separate demonstrable conflicts from possible contradictions in natural language. Record versions and diffs from the first editable resource. Detect changes made outside AgentBase. Preview changes, take protected backups and restore without silently overwriting subsequent edits.

**1.4 Capabilities and permissions.** Compare access across agents and projects. Trace each result to its source. Include risk findings for exposed credentials, insecure MCP settings, newly executable hooks and expanded access. Track skill and plugin origin, revision and dependency changes.

**Early Phase 3 experiment.** Try two runtimes from Claude Code, Codex and OpenCode. Launch them normally, observe one successful and one failed run in each, and try to link the events to an environment snapshot. Test an offline interval. Use the results to choose supported integrations and set expectations for the first live view.

**Milestone.** A developer can locate a setting, explain which source wins, preview its impact and recover from an edit without hunting through files.

### Phase 2 — Reusable configurations and portability

The [Linux profile workflow](profiles.md) supports typed settings and references to existing local resources. File-based collections are pinned to explicitly reviewed releases. AgentBase does not host a registry or verify publisher identity.

**2.1 Profiles.** Let a developer assemble a named configuration from selected skills, MCP declarations, instructions, hooks and settings. For example, a user-created “Backend developer” profile might include review instructions and a database tool reference. Assign it to agents or projects. Record versions, dependencies and per-target exceptions. Keep machine paths and secrets in local bindings.

**2.2 Compare and synchronize.** Show desired versus actual state per target. Classify each change as compatible, needing a mapping, conflicting or unsupported. Let users keep a local override, take the profile value or skip an item. Preview affected shared files and access changes. Detect drift, record results and offer rollback. Reapplying an unchanged profile should produce an empty diff.

**2.3 Share and reproduce.** Export a versioned manifest suitable for Git. Import on a clean machine, resolve local references and review changes before applying. Support private team collections and, later, community collections with visible origin, pinned versions and trust review. Never activate an imported executable hook or launch a server during inspection.

**Milestone.** A developer can reproduce a supported environment on a second machine or compatible agent, explain every exception and recover the prior state. Shared profiles contain no private session data.

### Phase 3 — Agent observability and security

The [local inbox](inbox.md) combines current file findings and evidence from retained sessions. Its first synthetic review fell below the actionability target. Runtime security heuristics remain experimental. This phase evolves continuously. A minimal end-to-end investigation should be tested early. The following stages describe the production capabilities and the order in which to expand them.

| Stage | What the developer can do | First deliverable |
| --- | --- | --- |
| **3A · Runtime discovery** | Find direct and delegated sessions, group by project, environment or execution, inspect lifecycle, working directory, branch, process, freshness and available configuration links. | Live dashboard with status, recent activity and errors |
| **3B · Execution observability** | Search normalized events, inspect steps, commands, tool results, workspace changes, durations, tokens and costs where available. See gaps, source details and associated snapshots. | Searchable chronological execution timeline |
| **3C · Security monitoring** | Connect configuration findings to activity, review sensitive access and permission changes, inspect evidence, confidence, severity and affected sessions. | Combined configuration and runtime findings view |
| **3D · Investigation** | Reconstruct observed steps, trace dependencies, compare successful and failed runs and inspect what was configured, available or used. Separate confirmed facts from possible causes. | Evidence-linked investigation with a redacted summary |
| **3E · Operational awareness** | Find blocked or failed work, milestones and security alerts without watching the dashboard. Group related findings, set thresholds, acknowledge incidents and review project health. | Configurable activity and security inbox |

Store historical session metadata under a retention policy. Allow search by project, runtime, session, time, tool and outcome. Model running, idle, waiting, completed, failed and unknown states. Display capture gaps throughout the dashboard, timeline, alerts and investigation summary. A silent integration cannot establish that a project is safe.

**Milestone.** A developer can identify which agents are running, what they are doing, what tools and context they used, what failed, what may be unsafe and who or what was affected. For every answer, they can inspect the evidence or see why it is unavailable.

### Phase 4 — Advanced multi-agent observability

Try the [local workflow investigation](traces.md) with synthetic evidence. The preview reads a [versioned file](trace-format.md). Team deployment and human validation remain open.

**4.1 Relationships and delegation.** Trace a task from a parent to subagents and across handoffs. Link verified parentage, dependencies, retries, concurrent work and instrumented communication. Preserve independent timelines when identifiers are missing. Distinguish explicit links, proposed correlations and unresolved relationships in the graph.

**4.2 System analysis.** Understand where a workflow stalled, which dependency delayed it and which activities repeated. Compare tool use, failure patterns, elapsed time and resource costs across branches. Avoid double-counting nested work. Show partial totals when providers omit metrics.

**4.3 System security.** Follow a suspicious action across delegation boundaries. Compare a child's capabilities with its parent's, identify unexpected permission expansion and connect downstream effects to affected sessions and tools. Provide a reviewable audit record with provenance and known gaps. Treat unusual delegation as a signal for investigation.

**4.4 Open integrations and team deployment.** Publish versioned ingestion contracts for runtimes, orchestrators and third-party security tools. Map compatible identifiers and semantics to OpenTelemetry. Support replay and schema evolution. Offer deployment and retention choices with authenticated ingestion and access scoped to teams and projects.

**Milestone.** A team can reconstruct and investigate a workflow across at least two orchestration ecosystems, including a failed handoff and an unobserved interval. The graph explains its limits and never schedules or controls the agents.

### How releases cross phase boundaries

| First release candidates | Scope | Decision they inform |
| --- | --- | --- |
| Foundation | Phase 1 registry, snapshots, diffs and rollback, plus the Phase 3 prototype | Which integrations provide trustworthy evidence? |
| Configuration intelligence | Phase 1 hooks, settings, capabilities and deterministic findings | Can users explain and safely change effective access? |
| Live visibility preview | A narrow 3A and 3B workflow on two validated runtimes | Do developers keep the view open or return during work? |
| Investigation preview | One 3B through 3D failure comparison with a configuration diff | Does the evidence help resolve a real failure? |

Follow the previews with the full portability, monitoring and multi-agent work in the [delivery plan](plan.md). Use recurring investigations, setup friction and finding quality to adjust effort. Keep portability in Phase 2 even when a runtime preview ships earlier.

## Technical direction

- **Build for AgentBase.** Put new backend behavior in Rust. Reuse the React frontend and local transport where useful. Test the new workflows directly and assign one writer to each resource.
- **Model resources and provenance together.** Give a project, worktree, integration, resource, revision and session separate identities. Represent a shared file once with multiple consumers. Record scope, source, observed time, version, confidence and whether the runtime confirmed use. Keep redacted history separate from protected recovery copies.
- **Normalize events at the adapter boundary.** Preserve source IDs, event type, source and receipt times, session and parent IDs, sequence when known, outcome, evidence references and schema version. Retain safe source-specific fields. Handle replay, gaps, clock differences and late events. Consider OpenTelemetry trace and span mapping from the first prototype. Expose documented ingestion APIs once the model holds up across integrations.
- **Prefer supported evidence.** Try official APIs and event streams first, then supported hooks or telemetry, then structured local records. Use filesystem and process signals as supplementary clues. Document consent, version dependencies, reconnect behavior and blind spots.
- **Keep data local by default.** Minimize collection. Require explicit opt-in for sensitive event capture. Redact before logging, durable storage and export. Protect local API and stream access. Define retention, purge and recovery behavior before collecting real histories. Test with synthetic data.

## How we will judge progress

The main question is whether developers come back while working, even when they have no configuration changes to make. In an [opt-in pilot](pilot.md), track the share of activated developers who use monitoring or investigation again the following week without editing settings. Report setup-only use separately. Use interviews to learn which decision a view helped them make.

The following are **proposed pilot targets**, with no measured baseline yet.

| Task | Initial test |
| --- | --- |
| Find an existing environment | First useful inventory in under 60 seconds on a documented fixture |
| Diagnose a configuration issue | Median under two minutes in a seeded troubleshooting exercise |
| Recover from an edit | Restore every supported rollback fixture, including interrupted writes |
| Discover live sessions | Above 95% of known supported launches in controlled runs, reported per integration |
| Locate a failed step | Median under 30 seconds from opening a failed session |
| Review high-severity findings | More than 90% actionable in a reviewed sample, with counts and missed seeded cases reported |

Publish sample sizes, coverage gaps and failure cases with the results. Prefer local measurements and consented feedback. No product analytics upload is required to run these exercises.

## Boundaries and positioning

AgentBase is a companion to agents and orchestrators. Keep authoring agents, running tasks on behalf of the user, scheduling subagents, replacing terminals or IDEs and prescribing bundled workflows outside the product. Integrate with those systems through documented interfaces.

For developers, test “See what your agents can do, what they did, and what changed.” For teams, test “One place to understand, monitor, and secure your AI agents.” The repository name is AgentBase. Verify package, domain and naming availability separately before changing public distribution.
