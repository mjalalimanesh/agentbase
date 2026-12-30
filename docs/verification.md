# AgentBase verification

From a clean checkout use Node 22, npm 10 and stable Rust with edition 2024, rustfmt and Clippy. The initial baseline was exercised on Ubuntu 26.04 x86_64 with Node 22.24.0, npm 10.9.9 and Rust 1.93.1.

```sh
npm ci
npm run verify
```

Verification stops on the first failure. To isolate a step, use the following commands in order. Rebuild after edits to TypeScript. The tests import compiled services.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
npm --prefix packages/backend run typecheck
npm --prefix packages/frontend run typecheck
npm run build
node scripts/test-harnesses.mjs
node scripts/test-inventory.mjs
node scripts/test-contracts.mjs
npm run verify:parity
node scripts/check-docs.mjs
```

For production browser workflows, run `npx playwright install chromium` once, then `npm run verify:browser` after building both the app and Rust worker. [Project browser checks](../scripts/test-project-browser.mjs) cover real worker responses, fallback, scan gaps, external changes, history comparison, confirmation, cancellation and deletion. Playwright is development-only. The [browser suite](../scripts/test-browser.mjs) checks navigation, API recovery, project selection and the primary resource views at desktop and narrow widths. Browser network requests are restricted to the fixture server.

Each test process creates and removes its own temporary home. CLI checks require an ephemeral loopback port and discard the CLI's startup output. [Fixtures](../scripts/lib/fixtures.mjs) cover every project skill root, shared aliases, missing targets, duplicate names, malformed metadata, overrides and several resource families. The [inventory test](../scripts/test-inventory.mjs) checks expected consumers, source counts and the [coverage matrix](integrations.md). To update the table after a reviewed change, run `node scripts/test-inventory.mjs --rust --write` and inspect the diff. The [harness](../scripts/test-harnesses.mjs) injects a fake skills runner. The [CLI suite](../scripts/test-contracts.mjs) loads [process and fetch mocks](../scripts/lib/mock-external.mjs). No credentials, agent launches or downloads are needed after dependencies are installed.

The [directory tests](../scripts/test-directories.mjs) start with no grants. They check the [access workflow](directories.md), preference isolation, stale previews, revocation during a stream, recovery and restart. [Chromium](../scripts/test-directories-browser.mjs) verifies the same review on desktop and mobile widths.

Linux recovery checks include a [timed permission diagnosis](settings.md#seeded-recovery-exercise), [multi-file interruption cases](settings.md#change-sets-on-linux) and [bundle pin changes](context.md). Browser times are scripted and machine-specific.

The Linux [profile regression](../scripts/test-profiles.mjs) crosses two isolated homes, two projects and two compatible agents. The [browser workflow](../scripts/test-profiles-browser.mjs) checks authoring, import, dry runs, assignments, changed dependencies, trust review, rollback and deletion. Both run with the standard suites.

Run `cargo test --workspace --locked --test security --test security_hooks -- --nocapture` for the annotated [security exercise](inbox.md#annotated-exercise). The [API](../scripts/test-inbox.mjs) and [production browser](../scripts/test-inbox-browser.mjs) suites check the notification and evidence boundaries.

[MCP consent tests](mcp.md#check-the-boundary) run in the API and browser suites with a mocked SDK and synthetic credentials.

The [capacity test](../scripts/test-worker-capacity.mjs) holds four fake workers open and checks cancellation, a full queue, timeout, stale trust, pipe failure and a disconnected writer. The [HTTP exercise](../scripts/test-agentbase.mjs) sends 12 simultaneous reads to the compiled worker.

For session context, `cargo test --workspace --locked --test origin` uses synthetic checkouts and a Linux byte forwarder. The [API exercise](../scripts/test-relationships.mjs) covers concurrency and offline collection. [Chromium](../scripts/test-relationships-browser.mjs) checks cross-session links and revocation. The [installed CLI experiment](runtime-experiment.md#hook-experiment) is optional and isolated from the normal regression suite.

[Workflow trace verification](traces.md#access-boundaries) covers prepared files in three external formats, HTTP replay, expiry, deletion, audit downloads and recovery. These tests require no runtime or collector.

The [pilot](pilot.md) runs in a disposable home on Linux. The suites verify scoring and the local browser worksheet. Browser automation supplies no participant data.

## Offline walkthrough

To create a single HTML file with twelve annotated screenshots, enable captures for the production browser checks. Use a fresh folder for the synthetic screenshots. The [generator](../scripts/walkthrough.mjs) embeds the selected images as they are. Never point it at a personal screenshot directory. The [offline check](../scripts/test-walkthrough-browser.mjs) loads every image, tests internal navigation and checks for overflow at desktop and phone widths.

After building both the app and worker and installing Chromium, run the following from the repository root on Linux.

```sh
export AGENTBASE_SCREENSHOTS="$(mktemp -d target/walkthrough.XXXXXXXX)"
npm run verify:browser &&
  node scripts/test-walkthrough-browser.mjs &&
  node scripts/walkthrough.mjs > target/agentbase-walkthrough.html
unset AGENTBASE_SCREENSHOTS
```

Open `target/agentbase-walkthrough.html` in a browser. Print in landscape to save a PDF with one screen per page. The captures and guide are local build artifacts. Each example uses a separate fixture. For interactive investigation, try the [practice pilot](pilot.md).

## Source CLI checks

- `node packages/backend/dist/index.js` uses HOST and PORT, defaulting to 127.0.0.1 and 3742. It writes a PID under the isolated home and removes it on SIGTERM. Production serves the frontend and SPA fallback on non-API paths. Unknown API paths return 404.
- The [authentication checks](../scripts/test-auth.mjs) verify loopback access, host and origin checks, file permissions, credential rotation and omitted request details. The [browser test](../scripts/test-auth-browser.mjs) checks loading, refusal, renewal, socket URLs and downstream write errors. See [local access](rust-backend.md#local-access).
- Projects are immediate child directories with files, subject to skips and a 200-project limit. The path-derived ID selects project content. Duplicate configured roots can repeat legacy results. A matching project skill takes precedence over a same-name global skill when selected. Without a project, lookup tries the global copy first.
- Skills and agents supply the compatibility matrix. Installed plugins, memories, instructions and MCP declarations are independent requests. The fixture locks in 400 for missing paths, 403 for a disallowed path and 404 for missing records. Older scanners can silently skip malformed files. Store requests use mocked search, trending and curated data.
- The /ws feed requires an approved origin and a credential as its first message. Query strings are refused. The test observes connected, remove and done with progress 100. These events describe application operations. Never infer a runtime action, load or live session from them.

The [recorded baseline](plan.md#phase-0--completed-baseline) includes a Node 22 failure when copying a staged DeepSeek bundle onto the directory reserved by the installer. The regression suite now requires successful copies, a single winner for concurrent installs, refusal of existing and late symlink targets, cleanup on failure and no remaining staging directories. Windows batch behavior needs a separate Windows run.
