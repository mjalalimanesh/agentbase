# AgentBase contributor guide

Read the [product overview](docs/product.md) and [delivery checklist](docs/plan.md) before choosing work. AgentBase is a new product that reuses parts of SkillHub Local. Backward compatibility with SkillHub Local is optional. Phase 0 is complete. Prioritize AgentBase workflows in Phases 1–4. The first audience is developers using multiple coding agents locally. Keep the product focused on configuration, observation and evidence-based security review. AgentBase does not orchestrate agents or enforce policy.

## How to work

- Follow the user's requested scope. For roadmap work, identify the checklist ID and read its phase exit criteria. If asked to continue without a specific task, start with the earliest ready unchecked item. The Phase 3 feasibility experiment can run alongside Phase 1.
- Keep changes small and reviewable. Check Git status and preserve unrelated local edits. Choose APIs, commands and data locations for AgentBase. Protect existing user files and keep distribution changes separate.
- Add or update a regression test for changed behavior. Use isolated temporary homes and projects. Mock downloads and process execution. Never use private prompts, credentials, logs or real agent configuration as fixtures.
- Check a task in [docs/plan.md](docs/plan.md) only after verification. Cite the test, reproduction or reviewed result. Record unsupported cases and update coverage when it changes. Leave incomplete milestones open.
- Summarize behavior changes, checks run, remaining risks and any unverified assumptions. Publishing, merging, deployment and changing distribution are separate tasks.

## Repository map

| Path | Responsibility |
| --- | --- |
| `crates/agentbase-backend` | Rust library and local worker. Add new domain behavior here. |
| `packages/frontend` | Existing React 19, Vite, TypeScript, Tailwind, Radix, Zustand, React Query and Router SPA |
| `packages/backend` | Current Fastify server, WebSockets and published `skillhub-local` CLI |
| `scripts/test-harnesses.mjs` | Pi and DeepSeek Harness regression checks using temporary homes and mocked downloads |
| `docs/product.md`, `docs/plan.md` | Product intent, evidence vocabulary, four phases and delivery status |

## Backend development

Use Rust for new backend work. Reuse the React client, Fastify bridge and existing fixtures where useful. Skip legacy parity and fallback work unless it directly supports a current product need. Test the AgentBase contract. Establish a single writer and a recovery path for each editable resource.

- Keep runtime-specific discovery and parsing in adapters. Separate filesystem access, process execution, storage and transport from domain decisions. Use explicit errors and preserve unknown fields during round trips.
- Test missing, invalid, shared and overridden paths, symlinks, precedence, concurrent edits, retention and rollback. Check OS-specific behavior on the relevant OS before claiming support.
- Give independent capabilities to discovery, editing, live activity, detailed tracing and security evidence. Configuration, installation and a live session need separate evidence. Preserve source, timestamp, scope, confidence and gaps. Never infer loading, tool use or success from a file on disk.
- Treat inspection as passive. A live MCP query can start a process or make a network request. Keep such actions explicit and consented. Never execute imported hooks or scripts during discovery or preview.
- Before writing, verify trusted paths, preview the diff, check for concurrent changes and provide recovery. Keep backup contents out of telemetry. Redact before storage, logging and export. Require consent for sensitive event collection and test deletion.
- Default to local-only access. Protect both HTTP and live streams. Keep secrets out of new logs and URLs. Do not expand the legacy token bootstrap behavior into new endpoints.

## Current development setup

- Vite on `localhost:5173` proxies `/api` and `/ws` to Fastify on `127.0.0.1:3742` by default. The CLI entry is `packages/backend/dist/index.js`. Production serves the frontend build with an SPA fallback. Check `HOST`, `PORT` and `SKILLHUB_FRONTEND_DIST` when troubleshooting.
- The existing token lives at `~/.skillhub/token` with mode `0600`. Keep it out of startup output. Do not include startup output in reports. All existing `/api/*` endpoints except `/api/auth/token` and `/api/health` require `x-skillhub-token`. The browser obtains a process-specific credential through a same-origin request. `/ws` requires a permitted origin and a credential in the first frame. Never put credentials into URLs. See [local access](docs/rust-backend.md#local-access).
- Use `@/` for frontend imports. Route backend calls through `packages/frontend/src/lib/api.ts`. Keep shared UI state in `src/stores/app.ts` and server queries in React Query.
- Legacy ESM imports use `.js` extensions. Routes live in `packages/backend/src/routes`, scanners and integrations in `src/services`. Review `directories.rs` and the read-only `trusted-dirs.ts` for project access and `mcp-client.ts` before changing live tool discovery.
- Root npm build and dev scripts run version synchronization. Check the diff for unrelated package or lockfile changes. Build output is ignored. Keep generated `dist/`, `target/`, local databases and private session data out of commits.

## Verification

From the repository root, use a stable Rust toolchain with edition 2024 support, rustfmt and Clippy. Commit the workspace lockfile.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For the existing application use Node.js and npm. In a clean checkout install dependencies with `npm ci`. Build before running the harness because it imports compiled backend modules.

```sh
npm --prefix packages/backend run typecheck
npm --prefix packages/frontend run typecheck
npm run build
node scripts/test-harnesses.mjs
```

Run `npm run dev` to build and select the Rust worker and start Vite and Fastify. Rebuild after Rust changes. The worker listens on private pipes. `npm start` builds the app and worker together. `npm run preview` serves the existing builds. A trusted absolute AGENTBASE_BIN overrides automatic worker selection. For UI changes, verify the affected workflow in the browser, including empty, loading, error and unknown states. For documentation changes, check relative links, checklist IDs and alignment between current behavior and planned features.
