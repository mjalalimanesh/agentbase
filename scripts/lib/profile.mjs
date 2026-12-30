import { join } from 'node:path';
import { put } from './fixtures.mjs';

export const profileItem = (slot, spec, requires = []) => ({ slot, spec, requires });
export const manifest = (items, name = 'Development tools') => ({ schema: 1, name, origin: null, items });
export const changes = [
  profileItem('switch', { kind: 'hooks', enabled: false }),
  profileItem('search', { kind: 'codex', key: 'web_search', value: 'cached' }),
  profileItem('duration', { kind: 'claude', layer: 'local', key: 'showTurnDuration', desired: 'on' }),
  profileItem('tips', { kind: 'claude', layer: 'project', key: 'spinnerTipsEnabled', desired: 'unset' }),
];

export async function seedProfile({ project }, name = 'bundle') {
  const shared = join(project, '.claude/settings.json');
  const local = join(project, '.claude/settings.local.json');
  const codex = join(project, '.codex/config.toml');
  const files = [shared, local, codex];
  const originals = [
    JSON.stringify({ disableAllHooks: false, spinnerTipsEnabled: true, unmodeled: 'PRIVATE_LOCAL_ONLY', hooks: {
      Stop: [{ hooks: [{ type: 'command', command: 'sh ./scripts/check.sh' }] }],
    } }),
    '{"other":5}',
    "web_search='live'\n[features]\nhooks=true # PRIVATE\n",
  ];
  await Promise.all(files.map((file, index) => put(file, originals[index])));
  const script = join(project, 'scripts/check.sh');
  const bundle = join(project, '.agents/skills', name);
  await put(script, 'echo PRIVATE_SCRIPT > must-not-run');
  await put(join(bundle, 'SKILL.md'), 'PRIVATE_INSTRUCTIONS');
  await put(join(project, 'AGENTS.md'), 'PRIVATE_INSTRUCTIONS');
  await put(join(project, 'CLAUDE.md'), 'PRIVATE_INSTRUCTIONS');
  await put(join(project, 'plugins/team/.claude-plugin/plugin.json'), { version: '1.0.0' });
  await put(join(project, '.mcp.json'), { mcpServers: {
    PRIVATE_NAME: { command: 'PRIVATE_MCP', args: ['PRIVATE_ARG'] },
    PRIVATE_UNSAFE: { command: 'fixture', env: { API_KEY: 'PRIVATE_SECRET' } },
  } });
  return { files, originals, shared, local, codex, script, bundle };
}

export function profileApi(request, id) {
  const root = '/api/agentbase/projects/' + id + '/profiles';
  const index = () => request(root);
  const query = (body, status) => request(root + '/query', { method: 'POST', body, status });
  const write = (operation, status, confirm = true) => request(root + '/write', { method: 'POST', body: { operation, confirm }, status });
  const review = (draft, status) => query({ action: 'review', draft }, status);
  const show = (version, compare) => query({ action: 'show', version, compare });
  const save = async (document, base = null) => {
    const draft = { document, base };
    const plan = await review(draft);
    return (await write({ action: 'save', draft, token: plan.token })).version;
  };
  const preview = (selection, status) => query({ action: 'preview', selection }, status);
  const assign = (selection, token, apply, status) => write({ action: 'assign', selection, token, apply }, status);
  return { root, index, query, write, save, show, review, preview, assign };
}
