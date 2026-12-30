
# Investigate a workflow

Open a project, choose **Traces** and select **Open example**. This loads a [synthetic workflow](../packages/frontend/src/lib/examples/workflow.json) into the local preview. You can investigate and download an audit without saving the trace. Returning to **All traces** closes the preview.

1. On **Map** follow the planning agent through the verification handoff into the failed LangSmith workflow. Select a step to inspect the incoming and outgoing evidence. **Show inferred** reveals a proposed path from release to recovery. The release handoff still has no recorded recipient.
2. Switch to **Timeline**. The same step stays selected. Look for concurrent work and the second attempt at the shell test. **Diagnostics** shows two failures of one task and a reported wait of 1.3 seconds. The reported wait does not explain why the tests failed. On traces with disjoint intervals, expand the uncovered time in **Timeline** and select the steps before and after each gap. An open step could still be active during the gap.
3. In **Security**, compare sender, expected and recipient permissions. The recipient gained network and project write access beyond expectations. The trace reports network use. Check the permission change, sensitive access signal, retry and downstream review. Open the recorded links to see why the incident groups these observations.
4. Open **Audit** to review the exact text before downloading. It uses shortened local identifiers, categories and relative times. Diagnostic matches cite their steps, measured waits and links. Compare attempts and check the reported inactivity budget against the last progress and cutoff times. The audit uses the earliest reported start as its origin. Timeline offsets use the first complete interval. Treat the result as sensitive. Citations can be correlated with the local evidence and data outside AgentBase. The file contains no raw prompts, error strings, credentials or original span IDs. Never infer authenticity or complete coverage from an import.

## Follow a step

Search on **Map** or **Timeline** by step number, outcome, stage, tool, source or runtime. Combine terms such as `shell failed`. Paste the shortened span, task, call, operation, measurement, source, finding or link ID from the audit to look up matching steps. Only local fingerprints are searchable. Search text stays in this view. Enter and Shift+Enter move through matches. Escape clears the filters.

Select a step, then choose **Same task** to compare attempts sharing a task ID. **Upstream** and **Downstream** follow only the recorded work links used by incident analysis. The starting step stays fixed while you select results. Delivery steps on the route appear for context. They do not establish a second sender. Inferred routes, messages and generic references do not extend a work path. **Transfers** includes all handoff spans, even those with missing delivery, and the endpoints of recorded handoffs and delegations.

Filters keep the original step numbers, scale and totals. The evidence panel includes all links for the selected step. Following a citation outside the current result clears the filters. Diagnostics, security and audit always cover the full trace.

## Bring your own evidence

Prepare a [version 1 document](trace-format.md) from instrumentation you are allowed to inspect. Remove raw bodies, paths, personal data and secrets at the source. Include explicit delivery observations to connect systems. A third-party scanner can add `findings` to the document or submit a separate batch with the same workflow and source trace identifiers. Missing recipients and findings with unknown spans stay unresolved.

Choose **Review file**, select a retention period and click **Preview locally**. The browser sends the file to the local server for projection. The raw file can pass through process and browser memory. The reader discards free text and does not contact the provider. Check the project, sources, changes, coverage and expiry. Saving requires a second confirmation. If a competing update or interrupted response prevents confirmation, choose **Review again**. This repeats the preview with your selected file. A completed save opens as a replay. Review any new differences and confirm them separately. A failed delete refreshes the record before you can retry. An import has no effect on collection consent or agent configuration.

Per workspace the [private database](rust-backend.md#local-storage-decision) holds up to 24 workflows. Choose 1, 7 or 30 days from the first save. Later batches never renew the lifetime. Access prunes expired traces. An inactive store may retain expired bytes until reopened. A full store refuses new workflows until space becomes available. Delete an individual trace from its detail page. Deletion removes its stored projection. It cannot erase source files, downloaded reports, backups or information open in another tab. Refresh other views after deletion.

To recover after deletion, preview and save the authorized source again, including any subsequent batches. A downloaded audit alone cannot restore a trace. AgentBase keeps no hidden recovery copy. The date and revision of a new import will differ. A stale confirmation cannot restore or delete it.

## Local HTTP API v1

Use `/api/agentbase/projects/{id}/traces/v1` as the base. The route ID comes from the trusted project list. Use the returned `project` fingerprint in all bodies. Both must resolve to the same workspace. Send JSON with the local `x-skillhub-token` header on every request. Keep the token out of URLs, logs and exports. Access requires the loopback service and a permitted browser origin. Keep browser and service on the same origin or use the development proxy.

| Request relative to base | JSON body | Successful result |
| --- | --- | --- |
| GET | None | `version`, `project`, `capacity` and `records` sorted by most recent write |
| POST /query | `project` and record `id` | `summary` and `report` |
| POST /preview | Batch | `change`, `review`, `keepDays`, `expiresAt`, `addedSpans`, `updatedSpans`, `addedLinks`, `addedFindings` and combined `report` |
| POST /import | `batch`, returned `review` and `confirm: true` | Saved summary |
| DELETE | `project`, record `id`, current `revision` and `confirm: true` | `{"deleted":true}` |

A batch has exactly `project`, `keepDays`, `reviewSensitive: true` and `document`. Pass the entire file as a JSON **string** so the worker can reject duplicate keys. Keep the encoded request under 1 MiB. Summaries contain `id`, `revision`, `firstAt`, `updatedAt`, `expiresAt`, `keepDays`, `spans`, `sources`, `gaps`, `incidents` and `failures`. Times are Unix milliseconds. A new preview has no expiry time until saved. Reports include `graph`, `analysis`, `security` and the exportable `audit`. The `graph.workLinks` array lists the relationship IDs eligible for path traversal. See the [response types](../packages/frontend/src/lib/traces.ts) and [executable client](../scripts/lib/traces.mjs).

- `create` starts a trace. `extend` adds observations or advances existing open work. Resend the same identity, start, role and annotations to close an open span. Progress can advance and missing use or measurements can arrive. Closed records cannot be rewritten. A cutoff only moves forward.
- `replay` adds no evidence. Repeating the last accepted import after a lost response can return the saved receipt without another write. An earlier open observation cannot reopen a finished span. Contradictory records reject the batch.
- Save checks the projected batch, resulting trace, effective retention and workspace generation together in a transaction. A competing write, expiry or deletion can invalidate a preview. Inspect the new result before confirming again.
- Handle 400 for malformed requests, 401 for missing or invalid authentication, 403 for scope or consent denial, 404 for missing records, 409 for stale or conflicting evidence, 413 for transport size, 422 for an unsupported document or limits and 503 for unavailable storage or worker. Never log rejected documents.

## Access boundaries

The current service is single-user. The local owner administers trusted directories, credentials, storage and retention. A holder of the local application credential can read, import, export and delete across all configured projects on this machine. Workspace-specific IDs protect against mixing two selections. They do not isolate two people sharing one credential or operating system account. Keep the service off shared networks. Use a reviewed export for a team exercise.

A shared service would need the following controls before deployment. These are design decisions for a future release.

| Owner | Boundary |
| --- | --- |
| Organization administrator | Verify human identity through the organization's sign-in provider. Enroll short-lived service identities separately and revoke membership centrally. Membership administration grants no default access to evidence. |
| Project owner | Assign project-specific roles. Select a retention window within the organization limit. Approve deletion and restoration. Review access records. |
| Collector | Submit allowlisted batches only to its assigned project and source. Use separate scoped credentials with rotation and revocation. No listing, querying or audit downloads. |
| Investigator | Read an assigned project's reports. Require an additional export grant for sharing. Keep file previews and exports inside the same authorization boundary. |
| Audit reviewer | Read authorized redacted audit records and access history. Exclude raw telemetry, credentials and administrative mutation rights. |

Bind project and tenant to the authenticated principal on every operation, including background jobs, exports and restores. Isolate storage and encryption keys per tenant and partition records by project. Deny by default. Record actor, project, operation, time and outcome for access, role changes, export, deletion and restoration in a protected administrative log. Never record the document or credential there. Apply an organization-approved maximum lifetime to backups and logs and reapply deletion records before exposing a restore. Test revoked users, expired credentials, tenant isolation, access changes during review and restore before enabling any shared access.

The [local API tests](../scripts/test-traces.mjs) exercise cross-project denial, consent, replay, service restart, deletion and reimport. [Storage tests](../crates/agentbase-backend/tests/trace_store.rs) cover expiry and concurrent revisions. [Chromium](../scripts/test-traces-browser.mjs) checks the map, linked views, redaction, audit download and deletion. These checks cover one local owner. Shared identity and role enforcement remain unimplemented.
