# Trace format v1

AgentBase reads deliberately prepared JSON files. No model client, running agent, provider account or telemetry exporter is needed. A file can describe a workflow that never ran. All imported evidence is a claim by its source.

See [Investigate a workflow](traces.md) for the UI, HTTP API, retention and access boundaries.

## Examples

- The [workflow example](../packages/frontend/src/lib/examples/workflow.json) contains 12 synthetic spans in three source formats. A planning agent hands off a validation run to a second ecosystem. One task fails twice, a reviewer sends a message and a second handoff has no observed destination. A proposed association remains separate. Two external findings and one flagged permission expansion form one review group.
- The [OpenTelemetry example](../crates/agentbase-backend/tests/fixtures/traces/otlp.json) includes a recorded parent, an independent generic link, a failed model request and a total of 28 tokens. Fictitious names, outputs and error text test the privacy boundary.

Run `cargo test --workspace --locked --test traces` for the [conformance suite](../crates/agentbase-backend/tests/traces.rs). It uses synthetic wire shapes. It does not validate a particular vendor release, agent execution or live collector.

## Contract

Use one UTF-8 JSON object with unique property names. The maximum input is 384 KiB and 48 nested containers. Additional fields are ignored. Unsupported versions, source formats, ambiguous identifiers, invalid references and unsupported control values reject the whole file. There are no instructions to run or URLs to fetch.

| Field | Meaning |
| --- | --- |
| version | Integer 1 |
| traceId | The outer workflow identifier, shared between cooperating sources and batches |
| observedThroughMs | Optional Unix millisecond cutoff supplied by the instrumentation for evaluating open work |
| sources | 1–24 source namespaces. Each needs an id, format and traceId. Its spans array can be omitted when a batch only refers to earlier records. Maximum 192 spans per trace. |
| details | Optional list of annotations for spans included in this batch. At most one per span. |
| links | Optional explicit evidence or hypotheses. Up to 512 records including generic OpenTelemetry links. |
| findings | Optional third-party observations. Up to 96 per trace. |

Use opaque identifiers of 1–128 ASCII letters, digits, underscores, hyphens, periods or colons. A span reference is a source alias, slash and native span ID, for example `worker/report`. Aliases are local to a file. A span's identity uses the project, outer workflow ID, source format, native trace ID and native span ID. Spans with matching tool names, agent names or timestamps never establish a link. Never place secrets or personal data in identifiers. Local fingerprints allow correlation and can be guessed for predictable inputs.

## Sources

Each source contains only one native trace. Collectors should omit all text and unused fields before providing JSON to AgentBase. [Adapters](../crates/agentbase-backend/src/traces/input/adapters.rs) project an allowlist even if unexpected data is present. Numeric times use Unix milliseconds. Offset timestamps use RFC 3339 and are truncated to milliseconds. A missing zone, missing start or inconsistent order is visible as a gap or timing mismatch. Unknown operation types map to other.

| format | Matching fields and interpretation |
| --- | --- |
| `agentbase` | Required `id` and optional matching `traceId`. Use `parentId` (null for a root), `role`, `startMs`, `endMs` and `outcome`. Roles are workflow, agent, model, tool, handoff, message, check and other. Outcomes are open, finished, succeeded, failed, interrupted and unknown. |
| `agentsSdk` | [OpenAI Agents Python span exports](https://openai.github.io/openai-agents-python/ref/tracing/spans/) with object `trace.span`, `id` prefixed `span_`, `trace_id` prefixed `trace_`, `parent_id`, `started_at`, `ended_at` and `error`. The [span data type](https://openai.github.io/openai-agents-python/ref/tracing/span_data/) maps agent, generation, response, function, handoff and guardrail to local categories. An error marks failure. Ending with null error means finished. The two agent names on a handoff cannot identify a receiving span. |
| `langSmith` | [LangSmith run records](https://docs.langchain.com/langsmith/run-data-format) with UUID `id`, `trace_id` and optional `parent_run_id`. Pass `start_time` and `end_time` with an offset. The adapter uses `run_type`, `error`, `status` and optional `total_tokens`. Chain is a workflow. A non-null error overrides status. Automatic pricing or currency conversion is unsupported. |
| `otlp` | Extract the spans from one [OTLP JSON](https://opentelemetry.io/docs/specs/otlp/) scope and group by trace. Use nonzero hex `traceId` (32 characters), `spanId` (16) and optional `parentSpanId`. Convert decimal-string nanoseconds in `startTimeUnixNano` and `endTimeUnixNano` to milliseconds. Numeric [status codes](https://github.com/open-telemetry/opentelemetry-proto/blob/main/opentelemetry/proto/trace/v1/trace.proto) 1 and 2 mean success and failure. Unset is unknown. Generic links remain references. Use up to 32 per span. A reported dropped link is a coverage gap. |

The OTLP adapter recognizes selected [GenAI attributes](https://opentelemetry.io/docs/specs/semconv/registry/attributes/gen-ai/). Send `gen_ai.operation.name` as `stringValue` with invoke_agent, invoke_workflow, execute_tool, chat, generate_content or text_completion. For a model span supply `gen_ai.usage.input_tokens` and `gen_ai.usage.output_tokens` as decimal `intValue` strings. Only the sum is retained. Cached tokens are never added separately. SDK generation and response usage likewise needs both `input_tokens` and `output_tokens`. Missing measurements stay unknown.

## Supplemental evidence

Use `details` to add explicit measurements or instrumentation. All fields other than `span` are optional. Collectors must have their own basis for each assertion.

- Supply `taskId` and a positive `attempt` number to identify one try at a task. Use the same two values on all spans belonging to that attempt. A retry needs a new, higher attempt number on the same task. A runtime is an optional AgentBase integration ID from the [registry](../crates/agentbase-backend/src/registry.rs). An optional `stage` is one of planning, research, implementation, build, test, review, release, recovery, dataAccess or verification.
- Only tool spans accept `tool`, `operationId` and `callId`. The classes are shell, read, write, search, network, mcp, agent and other. The operation ID identifies equivalent work across calls. The call ID identifies one invocation even when multiple sources report it. Do not use arguments as keys.
- `grants` and `used` are independent arrays of readProject, writeProject, outsideProject, shell, network, secrets, delegate and admin. An empty set reports none. A missing set means unknown. There is no implicit hierarchy.
- `budgetMs` is the allowed interval without progress. `lastProgressMs` is a source timestamp. Both and the envelope cutoff are required for a possible stall.
- `measurement` requires a shared `id`, a `scope` of direct or inclusive, and at least one nonnegative integer among `tokens`, `cpuMs` and `costMicrosUsd`. Each counter is bounded by 10,000,000,000,000. A supplied measurement replaces the native estimate in full. Direct means the span alone. Inclusive covers its native parent tree below it. Use the same measurement ID for duplicate reports in different systems. Cross-source billing equivalence is otherwise unknown.

For each `links` entry supply a unique `id`, `from` and `to` span references and a `kind` of delegation, handoff, dependency, retry, message or reference. A dependency points from prerequisite to consumer. A null destination explicitly records an uninstrumented endpoint. Reference a known endpoint by ID even if it has not arrived. For a handoff or message, `via` can identify the carrier span. A carrier with a known parent must agree with the sender. Treat a handoff span as a single delivery. Both a direct link from that span and an instrumented link naming it in `via` refer to the same carrier. Conflicting claims about its sender, recipient or expected grants leave the delivery unresolved, even if a named recipient's span is still missing. A null endpoint adds no recipient claim. Proposed links never veto a recorded delivery. An agent can send separate handoffs without a shared carrier. Only a handoff or delegation can declare `expectedGrants`. Set `planned` on a retry when appropriate. Use `waitMs` for a measured wait, never an estimated gap. Set `proposed` to true for a hypothesis. Recorded parent links come from the native records.

Each `findings` entry requires `source`, `id`, `span`, `signal` and `severity`. An optional `atMs` is a source time. Signals are policyViolation, sensitiveAccess, permissionChange, suspiciousTransfer and untrustedInput. Severity is low, medium or high. A source ID scopes the finding ID. An unmatched finding remains visible and has no downstream attribution.

## Reading the analysis

Only resolved work links count toward the directed graph. Cycles, ambiguous carriers, failed reference checks and proposals never propagate effects. A message can establish observed communication without proving work was performed. A span with a handoff or message role but no recorded delivery has a visible gap. Source times can disagree even on a recorded relationship.

Elapsed time covers the earliest through latest valid complete intervals. Covered time is their union. The `analysis.timing.uncovered` list gives every positive gap between those intervals. Each entry has `startMs`, `endMs`, `after` and `before`. Follow the two span IDs to inspect the boundaries. A spanning parent counts as coverage. An open span cannot supply a complete interval. No estimate is made before the first interval or after the last. Missing instrumentation and unsynchronized clocks can produce gaps even while work continues. Summed work adds each span after subtracting the union of contained parent, handoff and delegation descendants, including through missing intermediate times. Parallel siblings can each contribute. This includes waiting time. CPU use requires separate counters. A repeated call with contradictory windows has no trusted contribution to summed work.

For each usage field, count the outermost inclusive report once, deduplicate measurement IDs and exclude disputed totals. An inclusive sum less than the direct work it covers is disputed. Only known values contribute. Gaps and unreported costs yield partial totals. A zero with no supporting observations is displayed as unknown for measurements.

[Diagnostic patterns](../crates/agentbase-backend/src/traces/analysis/patterns.rs) identify two failed attempts of the same task, three successful equivalent calls in an attempt, open work over its supplied inactivity budget and measured coordination waits of at least a second and at least one tenth of elapsed time. Planned retry targets are excluded. These controls are experimental. They cannot establish whether an action was necessary.

[Handoff review](../crates/agentbase-backend/src/traces/security/mod.rs) compares reported capabilities and use at both endpoints. Unexpected growth needs a reported expected set. Using an unexpected expansion, apparent use outside the grant or observed network and secret use together can warrant urgent review. A high-risk expansion with no expected set is unreviewed. No rule demonstrates compromise. Investigate against the original evidence and its scope before taking action.

Incidents group findings on a common span or along recorded work paths between signalled spans. Two branches with only a shared consumer stay separate. Downstream spans identify work to review. They do not establish that every linked action took place after a signal or was affected. Source coverage and timing gaps remain visible in the local graph and audit.
