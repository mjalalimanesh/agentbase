# Run a local AgentBase pilot

Try the investigation and monitoring workflows with disposable projects before connecting a real runtime. The [pilot](../scripts/pilot.mjs) includes an individual exercise, a team exercise and a practice mode. The [product targets](product.md#how-we-will-judge-progress) still need measurements from consenting participants.

## Start

On Linux, from the source checkout with Node 22 and a stable Rust toolchain that supports edition 2024, run the following commands.

```sh
npm ci
npm run pilot
```

If both builds are already current, `node scripts/pilot.mjs` starts the same exercise directly. To review static examples without starting a server, use the [offline walkthrough](verification.md#offline-walkthrough).

1. Paste the printed `file:///…/worksheet.html` address into a private browser window on this machine. Put the worksheet on the facilitator's screen. Use the app tabs for the participant. For a walkthrough on your own, choose **Practice**.
2. For a measured exercise, explain what is recorded, who can see it and when the files will be deleted. Get permission before timing anyone. Start a fresh pilot per developer or team. Let participants stop at any time.
3. Read each prompt verbatim. Open the linked evidence, then click **Start timing** as soon as the evidence is visible. The worksheet has no listener in the app. Allow for the reaction time of the facilitator. For comparisons mark the first step the participant identifies. Click **Stop and score** at the end of the answer. Keep the key hidden until all tasks are done.
4. Mark each correct observation. Score the first step identified even if the participant later revises it. Count missing and wrong answers as misses. Record any help. Use skip or interruption for unavailable evidence or an interrupted task. At the end ask which decision the view helped them make. The worksheet has no free-text field.
5. Review the complete JSON before choosing whether to download. Close the private window and type `q` and Enter in the terminal. Normal shutdown removes the temporary home, database, projects and worksheet. If the process was forcibly killed, check for the specific temporary directory printed at startup. Manage downloaded copies separately.

The [fixture](../scripts/pilot/environment.mjs) runs the production UI and Rust reader on loopback. It starts a separate local server with synthetic project roots, a private home, mocked downloads and simulated event inputs. No agent, shell tool or orchestration service runs. Collection is enabled only in those temporary projects. Real workspaces remain separate. The pilot is a normal local app process with your OS account permissions. Stay in the supplied projects. Do not add personal directories, secrets or real traces.

## Tasks

| Mode | Exercise | What to record |
| --- | --- | --- |
| Developer | Two comparisons in random order | Time to the first identified step and the full explanation. Check the event, outcome, configuration difference, limitations and citations separately. |
| Developer | Current activity | In the terminal press Enter for fresh observations. Check reported status, action, failure, available context, risk and the affected session in **sample project**. After a minute of silence the correct answer for unfinished work includes uncertainty. |
| Team | One saved workflow | Have one person follow the failure across the Agents SDK and LangSmith and another review the delegated access. Ask them to reconcile their evidence, unresolved links and access boundaries. Count this as one team. |
| Practice | All four | Rehearse or demonstrate. The summary excludes practice results. |

The comparison cases isolate a denial near a sandbox change and a test failure near an unrelated display change. The hub records configuration observations and reported outcomes. Exact command identity and active runtime policy remain unverified. Do not tell participants which case is the control. The team exercise uses the [synthetic trace](traces.md). It cannot validate a live provider or a team deployment.

## Summarize the scores

```sh
npm run --silent pilot:report -- /path/to/agentbase-developer-*.json /path/to/agentbase-team-*.json
```

Supply only the files you collected. Omit unmatched patterns. The [summarizer](../scripts/pilot/report.mjs) rejects malformed records and duplicate worksheet codes. It never joins sessions by person. One random code identifies one worksheet. A second launch creates another code, so keep only one result per intended participant or team.

- Report the number of developers, teams and assignments separately. `policyFirst` counts developers who encountered the denial first. Check for order effects before combining groups.
- Report skipped, assisted and unassisted counts together. Check counts and medians use unassisted attempts. `missedSteps` includes wrong and missing identifications. `correctWithoutTime` counts correct identifications with no button timestamp. Report both counts alongside each median.
- `timeToCorrectStep` uses only correct timed identifications. The proposed target is a median strictly under 30 seconds. `timeToFullExplanation` uses only answers passing all checks. Times are in milliseconds from the same start. An empty sample gives a null median. A fast median among few correct answers does not demonstrate success.
- The [scoring key](../scripts/pilot/exercises.mjs) defines the checks. Record the tested build, fixture, limitations, assistance and failure cases with the results. Do not mix practice or automated timings with the human sample. The worksheet measures investigation and understanding. It cannot estimate detection quality, actual incidents or everyday return use.

## Following week

Use a separate optional follow-up for developers trying AgentBase during real work. Agree on activation and the observation window before recruiting. One example is first successful use of a connected or imported session, then days 8 through 14 after activation. Ask whether they returned for monitoring or investigation, configuration only, both or neither. Include nonresponses in **unknown**. A practice run never counts as activation.

Provide at most one file with disjoint aggregate counts for that cohort, alongside the score files or on its own. The following example is illustrative.

```json
{
  "version": 1,
  "mode": "followup",
  "activated": 10,
  "monitoringOnly": 3,
  "setupOnly": 1,
  "mixed": 2,
  "noReturn": 3,
  "unknown": 1
}
```

The counts must sum to `activated`. The reported `monitoringOnlyShare` divides monitoring or investigation without configuration edits by **all activated developers**, including nonresponses. Report setup, mixed use and unknowns alongside this share. With no follow-up file the result is null. The worksheet schedules nothing and sends no telemetry.

The [scoring checks](../scripts/test-pilot.mjs) and [browser exercise](../scripts/test-pilot-browser.mjs) verify the mechanics on synthetic data. The checklist stays open for participants and follow-up.
