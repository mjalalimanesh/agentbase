// Synthetic input shared by the legacy scanners, HTTP tests and Rust parity checks.
// Import backend modules only after isolating HOME. Several cache paths at import.
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdir, mkdtemp, rm, stat, symlink, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';

export async function put(path, content) {
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, typeof content === 'string' ? content : JSON.stringify(content));
}

export function bundle(path, description = 'Synthetic skill') {
  return put(join(path, 'SKILL.md'), `---\nname: fixture\ndescription: ${description}\n---\n# Fixture\n`);
}

export function directoryLink(target, path) {
  return symlink(target, path, process.platform === 'win32' ? 'junction' : 'dir');
}

// Synthetic grants mirror the Linux worker's persisted representation. The
// production API tests exercise initial approval from an empty home directly.
export function grantPath(home) {
  return join(home,'.skillhub',process.platform === 'linux' ? 'agentbase-directories.json' : 'trusted-dirs.json');
}

export async function grantFixture(home, projects) {
  await mkdir(join(home, '.skillhub'), { recursive: true, mode: 0o700 });
  const meta = await stat(projects, { bigint: true });
  const data = process.platform === 'linux'
    ? { version: 1, grants: [{ path: projects, identity: String(meta.dev) + ':' + String(meta.ino),
      tag: randomBytes(32).toString('hex') }], previous: null }
    : [projects];
  await writeFile(grantPath(home), JSON.stringify(data), { mode: 0o600 });
}

export async function isolatedHome(run, { trusted = true } = {}) {
  const root = await mkdtemp(join(resolve(tmpdir()), 'agentbase-test-'));
  const home = join(root, 'home');
  const projects = join(root, 'projects');
  const project = join(projects, 'sample project');
  const original = { ...process.env };
  const env = {
    HOME: home, USERPROFILE: home, XDG_CONFIG_HOME: join(home, '.config'),
    PI_CODING_AGENT_DIR: join(home, 'custom-pi'),
    DSH_HOME: join(home, 'custom-dsh'), DSH_AGENTS_HOME: join(home, 'shared-dsh'),
  };
  try {
    await mkdir(home);
    Object.assign(process.env, env);
    assert.equal(homedir(), home);
    await put(join(project, 'package.json'), {});
    await put(join(home, 'skillhub.config.json'), { projectDirs: [projects] });
    if (trusted) await grantFixture(home, projects);
    return await run({ root, home, projects, project, env });
  } finally {
    for (const key of Object.keys(env)) {
      if (original[key] === undefined) delete process.env[key];
      else process.env[key] = original[key];
    }
    await rm(root, { recursive: true, force: true });
  }
}

export const projectConsumers = {
  '.claude/skills': ['claude-code'],
  '.agents/skills': ['codex', 'opencode', 'pi', 'deepseek-harness', 'cursor',
    'gemini-cli', 'github-copilot', 'cline', 'amp', 'antigravity', 'zed', 'warp'],
  '.pi/skills': ['pi'],
  '.dsh/skills': ['deepseek-harness'],
  '.windsurf/skills': ['windsurf'],
  '.continue/skills': ['continue'],
  '.roo/skills': ['roo'],
  '.goose/skills': ['goose'],
  '.hermes/skills': ['hermes-agent'],
};

export async function seedSkills({ home, project, env }) {
  for (const dir of Object.keys(projectConsumers)) {
    await bundle(join(project, dir, 'example'), 'Project copy');
  }
  await bundle(join(home, '.agents/skills/shared-global'));
  await bundle(join(home, '.claude/skills/example'), 'Global copy');
  await bundle(join(env.PI_CODING_AGENT_DIR, 'skills/native-pi'));
  await bundle(join(env.DSH_HOME, 'skills/native-dsh'));
  await bundle(join(env.DSH_AGENTS_HOME, 'skills/shared-dsh'));
  await put(join(project, '.agents/skills/example/assets/fixture.txt'), 'sample');
  await put(join(project, '.agents/skills/example/scripts/fixture.sh'), '# inert fixture');
  await put(join(project, '.agents/skills/example/references/README.md'), 'sample');
  await bundle(join(project, '.agents/skills/nested/child'));
  await put(join(project, '.agents/skills/bad/SKILL.md'), '---\nname: [\n---\n');
  await put(join(project, '.agents/skills/missing/README.md'), 'no skill here');
  await directoryLink(join(project, '.pi/skills/example'), join(project, '.agents/skills/alias'));
  await directoryLink(join(project, 'absent'), join(project, '.agents/skills/dangling'));
}

// One representative source per advertised resource family. No runtime is launched.
export async function seedResources({ home, project, env }) {
  for (const file of ['AGENTS.md', 'CLAUDE.md', 'GEMINI.md', '.cursorrules', '.clinerules',
    '.github/copilot-instructions.md', '.windsurfrules', 'memory-bank/context.md']) {
    await put(join(project, file), 'Fixture text');
  }
  for (const file of ['.codex/memories/MEMORY.md', '.claude/projects/example/memory/test.md',
    '.codeium/windsurf/memories/test.md', '.gemini/tmp/sample/chats/empty.json']) {
    await put(join(home, file), '[]');
  }
  for (const cache of ['.codex/plugins/cache/openai-curated', '.cursor/plugins/cache/cursor-public',
    '.claude/plugins/marketplaces', '.config/opencode/plugins/cache', '.gemini/plugins/cache']) {
    await bundle(join(home, cache, 'fixture/1/skills/packaged'));
    await put(join(home, cache, 'fixture/1/package.json'), { version: '1.0.0' });
  }
  const mcpServers = { fixture: { command: 'fixture-never-run', args: ['--fixture'] } };
  await put(join(env.PI_CODING_AGENT_DIR, 'mcp.json'), { mcpServers });
  for (const file of ['.claude.json', '.cursor/mcp.json', '.gemini/settings.json', '.cline/cline_mcp_settings.json',
    '.continue/config.json', '.codeium/windsurf/mcp_config.json']) {
    await put(join(home, file), { mcpServers });
  }
  const vscode = process.platform === 'win32' ? 'AppData/Roaming' :
    process.platform === 'darwin' ? 'Library/Application Support' : '.config';
  await put(join(home, vscode, 'Code/User/settings.json'), { github: { copilot: { chat: { mcpServers } } } });
  await put(join(home, '.config/zed/settings.json'), { mcp: mcpServers });
  await put(join(home, '.config/opencode/opencode.jsonc'), '// sample\n' + JSON.stringify({ mcp: mcpServers }));
  await put(join(home, '.codex/config.toml'), '[mcp_servers.fixture]\ncommand = "fixture-never-run"\n');
  await put(join(project, '.codex/config.toml'), '[mcp_servers.remote]\nurl = "https://example.invalid/mcp"\n');
  await put(join(project, '.cursor/mcp.json'), '{bad json');
}
