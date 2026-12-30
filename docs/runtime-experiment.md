# Structured runtime experiment

The first two sources are explicitly selected, noninteractive CLI streams. They let a developer run the tools as usual and pipe structured output to a passive local reader. AgentBase does not start tasks, read saved conversations, watch other terminals or install hooks. Interactive and desktop sessions remain invisible to these adapters.

## Source choices

| Source | Supported interfaces and alternatives | What users change |
| --- | --- | --- |
| Codex CLI 0.180.0 | [Non-interactive JSON Lines](https://developers.openai.com/codex/noninteractive/) provides thread, turn and item records. [Hooks](https://developers.openai.com/codex/hooks/) include SessionStart, PreToolUse, PostToolUse, Stop and subagent events. Non-managed hooks require trust. | Select `codex exec --json` for one thread. The normal output becomes a machine-readable stream. Runtime authentication, configuration, project trust, sandbox and approval policy still apply. No hook is required. |
| Claude Code 2.1.358 | [Print mode and the Agent SDK](https://code.claude.com/docs/en/headless) expose structured messages. [Hooks](https://code.claude.com/docs/en/hooks) include SessionStart, PreToolUse, PostToolUse, PostToolUseFailure, Stop and subagent events. | Select `claude -p --verbose --output-format stream-json` for one run. Use the runtime's normal authentication, permissions and trust decisions. No extra tool permissions, hook or partial messages are needed for the reader. |

The process running the reader needs access to the selected pipe. A live stream may contain sensitive messages, tool inputs, arguments and results. Avoid saving or forwarding raw JSON. Choose a project explicitly and permit only the metadata projection. A separate [hook experiment](#hook-experiment) tests manually configured handlers with Claude Code. Codex hooks remain untested.

## Controlled exercise

[observe.sh](../scripts/experiments/observe.sh) is an opt-in Linux experiment. It requires Bubblewrap, user namespaces, Python 3, Git and both CLI binaries. Run it from the repository root with `scripts/experiments/observe.sh`. It fails closed if the offline namespace cannot be created. The [driver](../scripts/experiments/protocol.py) runs with a disposable filesystem, one loopback interface, a cleared environment, new homes and linked Git worktrees. It talks to scripted in-memory responses only. It uses a [custom Codex provider](https://developers.openai.com/codex/config-reference/), ephemeral read-only Codex, and a minimal Claude client with only Read, no saved session and no external MCP. Its only shell fixture is a script returning a fixed status. The driver discards HTTP input, stderr and text blocks. Session IDs and tool identifiers are replaced before output.

The [sanitized fixture](../crates/agentbase-backend/tests/fixtures/runtime-events.json) contains four serial launches followed by four concurrent launches, two of each runtime in each group. Each launch had a distinct native ID. On Ubuntu x86_64 the [reader tests](../crates/agentbase-backend/tests/activity.rs) recovered eight sessions with eight correct terminal outcomes, zero duplicates and zero missed starts in this sample. No real service, model quality, credential flow or production workload was tested.

| Runtime and case | Known action | Observed evidence | What remains unknown |
| --- | --- | --- | --- |
| Codex success | Scripted response with no tool | Thread and turn began, error item present, turn completed, exit 0 | Error text intentionally discarded |
| Codex failure, twice | Requested fixture command then returned HTTP 400 | Command result failed with code 1, turn failed, exit 1 | Nested sandbox could not start. No evidence the script ran or returned its intended code 7. |
| Codex concurrent success | Requested the command then returned a successful response | Command failed with code 1, turn completed, exit 0 | A completed turn does not establish command success. |
| Claude Code success, twice | Read an existing synthetic file, finish | Read call and correlated result without an error flag, final success, exit 0 | Data returned by the tool discarded |
| Claude Code failure, twice | Read a missing file then return HTTP 400 | Read result flagged an error, final result had success subtype and error flag, exit 1 | Failure cause cannot be proved from the subtype alone. |

Both sources are useful for a narrow activity preview. Keep runtime errors separate from terminal state. Match tool results by invocation, prefer an explicit failure flag and leave unrecognized status unknown. The fixture assigns the project from each controlled launch. Neither stream proves a particular setting loaded, a parent session, or which configuration caused a failure. The [hook exercise](#hook-experiment) separately tests delegation. A tool invocation ID is insufficient evidence for session parentage.

## Event version 1

The source build now supports optional [command categories and review indicators](investigation.md#evidence-contract) with renewed consent. The original experiment used the narrower projection below.

The [event model](../crates/agentbase-backend/src/activity/mod.rs) contains a runtime, scoped session, source kind, source ID, workspace and optional verified worktree, optional parent, sequence, evidence ID, receipt time and optional source time. The [adapter](../crates/agentbase-backend/src/activity/adapter.rs) emits lifecycle, error, gap and tool evidence. It keeps a coarse tool class and optional invocation fingerprint, outcome, exit status, duration and numeric usage. Timestamps use Unix milliseconds. The sampled streams omit a usable event clock. Source time stays null. Sequence counts emitted records in pipe order. Runtime IDs are pseudonymized per workspace. A full replay of the same projection retains sequence and evidence IDs.

[Reconstruction](../crates/agentbase-backend/src/activity/state.rs) orders by sequence, collapses identical replay without refreshing liveness, counts missing positions and treats conflicting evidence as unknown. Missing terminal evidence at EOF marks a disconnect. An unfinished stream silent for 60 seconds becomes stale and unknown. This threshold is provisional. Earlier activity arriving late can fill gaps. A repeated raw line with no stable provider sequence cannot always be distinguished from a second identical action. A single run per pipe is required.

Map these events to the [OpenTelemetry logs data model](https://opentelemetry.io/docs/specs/otel/logs/data-model/). Use the event kind for EventName, receipt time for ObservedTimestamp, and source time for Timestamp only if known. Convert milliseconds to nanoseconds. Put scoped runtime, workspace, session, source, sequence, tool, evidence ID and outcome in attributes. Omit Body and unknown attributes. Do not set TraceId, SpanId or parent relationships without valid correlated identifiers. No network exporter is enabled.

## Hook experiment

Build the worker with `cargo build --workspace --locked`. Then run `scripts/experiments/observe.sh hooks` in the same Linux environment as the first exercise. The disposable offline driver supplies command hooks pointing only to the built observer inside the isolated filesystem. It creates a directory grant and grants session consent with additional context in each temporary home. The four print-mode runs use fixed provider responses. The driver checks identity links before printing only event kinds, outcomes, tool categories and child flags.

With Claude Code 2.1.358 the minimal `--bare` setup produced zero deliveries. Omitting that flag and passing the test settings explicitly enabled the hooks. Two direct Read cases use a present or absent file. Two further cases exercise the installed CLI's Agent tool and a Read-only child. The [loopback provider](../scripts/experiments/protocol.py) recognizes a constant in the synthetic child's instructions to direct the Read to that child, even if the parent requests its next response first. Each handler is a fresh observer process. No outside service, private input, live model or interactive permission decision is involved.

Three consecutive runs on Linux produced the following results.

| Case | Sessions and tool evidence | Limits |
| --- | --- | --- |
| Direct Read | 3/3 existing files succeeded, 3/3 missing files failed | In the missing-file cases the provider then returned HTTP 400. Only 1/3 included a separate StopFailure event before inspection. |
| Delegated Read | All six parent Agent calls succeeded. Each child had its own start, Read attempt, Read result and stop. Three reads succeeded and three failed as expected. All six parent IDs matched the containing session. | The parent Agent result arrived before the child's Read result in all six, including twice before the child's start was recorded. The observed order is local receipt order. |
| Terminal outcome | All twelve parent sessions and six children had an end signal. | Hook exit evidence left task outcomes unknown. A successful Agent call cannot establish that the delegated work succeeded. |

The sample exercises one level of delegation. Unseen hooks, missing starts and unsupported tools can leave gaps. These counts describe this exercise only.

[Two-worktree checks](../scripts/test-relationships.mjs) use synthetic hook deliveries for a delegated Read failure, a permission wait, idle notification, denial, eight simultaneous handler invocations, missing parent evidence, offline collection and server restart. Duplicate and late pipe evidence are exercised in the [stream tests](../crates/agentbase-backend/tests/activity.rs). [Origin checks](../crates/agentbase-backend/tests/origin.rs) cover processing through a real anonymous pipe, revocation, stale states and checkout boundaries. The [browser](../scripts/test-relationships-browser.mjs) follows a reported subagent failure and returns to the containing session. Interactive hook timing, deeper delegation, Codex hooks and live-provider behavior still need independent verification.
