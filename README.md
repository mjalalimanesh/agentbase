# AgentBase

*Understand your agents. From context to execution.*

AgentBase is a new product built with selected parts of SkillHub Local. It has no backward compatibility requirement. The goal is to connect what coding agents can access with what they actually do, so developers can investigate failures and review risks across projects.

- [Product overview](docs/product.md) covers the vision, the four phases and how we will measure progress.
- [Delivery checklist](docs/plan.md) tracks each task and its acceptance checks.
- [Coverage matrix](docs/integrations.md) shows tested integrations and gaps. [Verification](docs/verification.md) describes the isolated checks.
- [Contributor guide](AGENTS.md) explains the Rust backend, current development setup and verification commands.

| Phase | Goal |
| --- | --- |
| 1 · Configuration | Explain permissions and provenance, preview edits and recover earlier versions |
| 2 · Portability | Reproduce compatible environments across projects, machines and agents |
| 3 · Observability and security | Follow sessions, investigate failures and review evidence for risks |
| 4 · Multi-agent systems | Trace delegation and diagnose workflows across runtimes |

## Run AgentBase

Use Node 22, npm and stable Rust with edition 2024 support. The development server builds the [Rust worker](docs/rust-backend.md) automatically. Linux is the tested platform.

```sh
npm ci
npm run dev
```

For a single local server, use `npm start` and open [127.0.0.1 on port 3742](http://127.0.0.1:3742). It builds the UI, server and Rust worker. `npm run preview` reuses the existing local builds without compiling. Rebuild after source changes.

For development, open [localhost on port 5173](http://localhost:5173). On Linux, open **Settings → Project directories**, add the folder containing your projects and choose **Review changes**. [Confirm directory access](docs/directories.md) to start discovery. Older SkillHub lists need a fresh review. Use **Activity** to connect a [Codex or Claude Code session](docs/activity.md). Collection starts off. The [Inbox](docs/inbox.md) groups failures, blocked work and security findings with evidence links. The **Library** contains the existing configuration dashboard. Open a project to inspect skill sources, review [settings and permission changes](docs/settings.md), save snapshots and recover supported edits. Use [Profiles](docs/profiles.md) to compare and reuse settings across projects. Compare a failed session with a successful run in the same project or a [linked Git worktree](docs/investigation.md#compare-linked-worktrees-on-linux). Open **Traces** and try the [example investigation](docs/traces.md) to follow a failed workflow across systems. See the [delivery checklist](docs/plan.md) for coverage limits.

To try the app with disposable projects and synthetic session evidence on Linux, run `npm run pilot`. The [local pilot guide](docs/pilot.md) explains the scripted examples and optional scoring. If both builds are current, launch it directly with `node scripts/pilot.mjs`. You can also generate an [offline screenshot walkthrough](docs/verification.md#offline-walkthrough) from the browser tests.

The following section describes the inherited CLI. Its published package does not include the AgentBase worker.

## SkillHub Local

**One local dashboard for all your AI coding agents.**

<img width="1768" height="860" alt="image" src="https://github.com/user-attachments/assets/9449cc2a-1ec7-4f28-b90e-96cd0cc89d55" />


Skills · Memories · Instructions · Plugins · MCP Servers
_Claude Code · Codex · Cursor · OpenCode · Pi · DeepSeek Harness · Gemini CLI · Copilot · Windsurf · Cline and more_

Using Claude + Codex + Cursor? Your agent context is probably scattered across a dozen hidden folders. SkillHub Local puts all of it — skills, memories, instructions, plugins, and MCP servers — in one place you can actually see and manage.

## Install

Requires Node.js (v18+).

SkillHub uses the [skills](https://www.npmjs.com/package/skills) CLI under the hood for install/remove/update/search. It prefers a globally installed binary and falls back to `npx skills` (or `npx skills@<version>` via `SKILLHUB_SKILLS_VERSION`):

```bash
npm install -g skills
```

Then install SkillHub:

```bash
npm install -g skillhub-local
skillhub-local
```

Open `http://localhost:3742`. That's it.

## What you can do

### See everything

What skills, memories, and instructions does Claude Code have right now? What MCP servers are configured in Cursor? SkillHub scans your filesystem and shows it all in one dashboard — no more grepping through `~/.claude`, `~/.codex`, and `~/.cursor`.

### Move context between agents

Found a useful skill in Claude but want it in Codex? Copy or symlink it with one click. The agent matrix shows which skills live where, and fills the gaps directly.

### Clean up the mess

Surf stale memories, duplicate skills, and instruction files spread across projects. Spot what's global vs. project-scoped, what's installed where, and tidy it up from a single view.

---

## Features

- **Agent detection** — auto-detects 18 agents (Claude Code, Codex, OpenCode, Pi, DeepSeek Harness, Cursor, Gemini CLI, GitHub Copilot, Windsurf, Cline, Amp, Continue, Roo Code, Goose, Antigravity, Hermes, Zed, Warp), showing install status plus skill and plugin counts per agent
- **Projects** — point SkillHub at your code folders (Settings → Project Directories); each subdirectory becomes a project showing its skills, AGENTS.md files, memories, and MCP servers in one view
- **Skill management** — scan global **and** per-project skills (`.claude/skills`, `.agents/skills`, `.roo/skills`, … parsed from `SKILL.md`), install, remove, update, copy/symlink between agents, with per-agent install status and raw content editing
- **Skill store** — browse and search the skills.sh registry, one-click install to all detected agents
- **MCP servers** — scan server configs (JSON/JSONC/TOML) across 11 agents, including newer Pi releases, live tool discovery, OAuth flow, and per-server header/env credential overrides
- **Memories** — scan AI-learned context from Codex, Claude Code, Windsurf, Cline, and Gemini CLI; global and project-scoped, with inline editing and re-scan
- **Instructions** — scan user-authored rules across 12+ agents and `AGENTS.md`, with YAML frontmatter badges, inline editing, and configurable project directories
- **Plugins** — detect plugins in agent cache directories (Cursor, Codex), browse skills inside each plugin, and configure custom plugins via `skillhub.config.json`
- **Dashboard** — stat cards, per-agent and per-project context breakdowns, and a real-time activity feed over WebSocket
- **Settings** — default scope, install method (symlink/copy), theme, telemetry, and project directories with a native OS folder picker

## Pi and DeepSeek Harness

Both harnesses appear in the existing Agents, Skills, Matrix, Store, Projects, and Instructions views. Shared skill directories alone do not mark a harness as installed; its native home or a native project skill must exist.

| Harness | Native global skills | Native project skills | Shared skills |
| --- | --- | --- | --- |
| Pi | `~/.pi/agent/skills` | `.pi/skills` | `~/.agents/skills`, project `.agents/skills` |
| DeepSeek Harness | `~/.dsh/skills` | `.dsh/skills` | `~/.agents/skills`, project `.agents/skills` |

- `PI_CODING_AGENT_DIR` overrides Pi's global agent root; `DSH_HOME` overrides DeepSeek's global root; `DSH_AGENTS_HOME` overrides DeepSeek's shared global agent root. Set these in the environment when starting SkillHub, just as when starting the harness.
- Scanning follows directory symlinks/junctions and counts the same physical skill only once per agent and scope. Separate copies remain visible. As with other agents, project scanning covers configured project roots, not a running session's full ancestor/touched-file discovery.
- Pi store installs use the upstream `skills` CLI's `pi` target (shared Agent Skills directories). DeepSeek store installs stage the download with the CLI's `universal` target, then copy into DeepSeek's native skill directory; no unsupported `deepseek-harness` CLI argument is sent. DeepSeek installs use durable copies even when symlink mode is selected, so temporary downloads can be safely cleaned up. Copy/symlink between agents continues to use native directories for both harnesses.
- Pi global instructions are `AGENTS.md` with `CLAUDE.md` as a fallback in its global root, and the same fallback order applies to project roots. Newer Pi's `AGENTS.override.md` takes precedence when present. DeepSeek reads global `AGENTS.md` from its home, plus project `AGENTS.md`, `CLAUDE.md`, and their `.local.md` overlays.
- Newer Pi releases have native MCP configs in their global root's `mcp.json` and project `.pi/mcp.json`. Legacy Pi versions use extensions instead. DeepSeek configures MCP through Cordis YAML plugin patches, which this scanner does **not** currently parse; it does not invent a DeepSeek `mcp.json` path.
- Native DeepSeek copies are not tracked by the upstream CLI's update lock; their Update action is disabled. Reinstall after removing the native copy, or edit it directly. Updating another agent's shared copy does not update a separate DeepSeek native copy.
- Pi extension/package management, DeepSeek bundled skills/Cordis plugin management, standalone flat Markdown skills, and harness-specific memory providers are not managed by this integration; skill management uses directory bundles containing `SKILL.md`.

Focused regression checks (isolated temporary homes, mocked CLI downloads):

```bash
npm run build
node scripts/test-harnesses.mjs
```

Conventions are based on [Pi's skills documentation](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/skills.md), [Pi's MCP documentation](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md), and the installed DeepSeek Harness filesystem/instruction plugins.

## Setup details

Development from source:

```bash
git clone https://github.com/mjalalimanesh/agentbase.git
cd agentbase
npm install
npm run dev
```

Frontend on `:5173`, backend on `:3742`; Vite proxies `/api` and `/ws`.

> **Security note:** Installing a skill runs its code on your machine. Only install skills from sources you trust.

## Authentication

This source checkout accepts loopback connections only. The UI requests a temporary credential from the local server on its own origin. Local API clients can use the owner credential in `~/.skillhub/token` (mode `0600`). Keep it out of URLs and logs. The browser never receives the owner credential. Progress sockets authenticate before receiving events.

Use AgentBase on a trusted single-user machine. A native client on the same machine can supply browser headers. See [local access](docs/rust-backend.md#local-access) for the exact boundaries, API requirements and troubleshooting.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `PORT` | `3742` | Backend listen port |
| `HOST` | `127.0.0.1` | Loopback backend bind address |
| `SKILLHUB_FRONTEND_DIST` | `../../frontend/dist` | Override the production frontend build path |
| `SKILLHUB_SKILLS_VERSION` | — | Pin the `skills` CLI version used via `npx` |
| `SKILLHUB_LOG` | off | Enable method and status logging (`1` for info, or a pino level) |

## Tech Stack

- **Frontend:** Vite 6 + React 19 + TypeScript + Tailwind CSS v4 + Radix UI + Zustand + React Query
- **Backend:** Fastify 5 + WebSocket (ws) + gray-matter + smol-toml + marked
- **MCP:** `@modelcontextprotocol/sdk` (live tool discovery, OAuth flow)
- **CLI:** `npx skills` (non-interactive flags for install/remove/update/copy)
- **Store:** skills.sh registry via CLI search + HTTP API

## Project Structure

```
packages/
├── frontend/              # Vite + React SPA
│   └── src/
│       ├── components/
│       │   ├── dashboard/   # DashboardPage (stats, activity feed)
│       │   ├── skills/      # SkillsPage, SkillDetailPage, MatrixPage, CopyToAgentsDialog
│       │   ├── agents/      # AgentsPage (agent cards with skill/plugin counts)
│       │   ├── projects/    # ProjectsPage, ProjectDetailPage (per-project context)
│       │   ├── store/       # StorePage (search, trending, install)
│       │   ├── mcp/         # McpPage, McpDetailPage (servers, tool discovery, OAuth)
│       │   ├── plugins/     # PluginsPage (detected + custom plugins, expandable)
│       │   ├── memories/    # MemoriesPage, AgentMemoriesPage, MemoryDetailPage
│       │   ├── instructions/# InstructionsPage, ProjectInstructionsPage, InstructionDetailPage
│       │   ├── settings/    # SettingsPage (project access and library preferences)
│       │   ├── layout/      # Layout, Sidebar, PageHeader
│       │   └── ui/          # Radix-based primitives (button, card, badge, dialog, etc.)
│       ├── hooks/         # useWebSocket
│       ├── stores/        # Zustand state (agents, skills, progress)
│       └── lib/           # API client, types, utils
└── backend/               # Fastify server (also the skillhub-local CLI entrypoint)
    └── src/
        ├── routes/        # REST endpoints (agents, skills, projects, config, memories, instructions, browse, mcp, auth, health)
        └── services/      # Scanner, CLI executor, store API, plugins, memory/instruction/mcp scanners, mcp client + OAuth
```
