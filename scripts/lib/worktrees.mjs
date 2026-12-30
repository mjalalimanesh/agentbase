import { mkdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { bundle, put } from './fixtures.mjs';
import { connect } from './activity.mjs';

export const primary = fixture => join(dirname(fixture.project), 'main checkout');
export const apiRoot = id => '/api/agentbase/projects/' + id;
export const post = (body, status = 200) => ({ method: 'POST', body, status });

export async function worktreeFiles(fixture) {
  const main = primary(fixture);
  const dot = join(fixture.project, '.git');
  const data = join(main, '.git/worktrees/linked');
  await mkdir(join(main, '.git/objects'), { recursive: true });
  await put(join(main, '.git/HEAD'), 'ref: refs/heads/PRIVATE-main\n');
  await put(dot, 'gitdir: ' + data + '\n');
  await put(join(data, 'gitdir'), dot + '\n');
  await put(join(data, 'HEAD'), 'ref: refs/heads/PRIVATE-linked\n');
  await put(join(data, 'commondir'), '../..\n');
  await put(join(main, 'package.json'), {});
  await put(join(fixture.projects, 'unrelated', 'package.json'), {});
  await configure(fixture);
}

export async function configure(fixture) {
  for (const [project, mode, rule] of [
    [primary(fixture), 'workspace-write', 'ask'], [fixture.project, 'read-only', 'deny'],
  ]) {
    await put(join(project, '.codex/config.toml'), 'sandbox_mode = "' + mode + '"\n');
    await put(join(project, '.claude/settings.json'), { permissions: {
      [rule]: ['Bash(PRIVATE)'], allow: ['Read(PRIVATE)'],
    } });
    await put(join(project, 'AGENTS.md'), 'PRIVATE-INSTRUCTIONS-' + rule);
    await bundle(join(project, '.agents/skills/one'), 'PRIVATE-UNCHANGED');
    await bundle(join(project, '.agents/skills/two'), 'PRIVATE-' + rule);
  }
}

export function worktreeClient(fixture, request, projects) {
  const locate = path => projects.find(p => p.path === path).id;
  const id = locate(fixture.project);
  const peer = locate(primary(fixture));
  const root = apiRoot(id);
  const other = apiRoot(peer);
  const context = (project, connections = true) => request(apiRoot(project) + '/activity/consent',
    post({ enabled: true, connections, confirm: true }));
  const save = (project, status) => request(apiRoot(project) + '/history/worktree', post({ capture: true, confirm: true },status));
  const check = (body, status) => request(root + '/activity/worktrees', post({ peer, confirm: true, ...body },status));
  return { id, peer, root, other, save, context, check };
}

export async function worktreeSessions(fixture, request, client) {
  const lines = data => data.map(row => JSON.stringify(row) + '\n');
  const session_id = 'PRIVATE-SUCCESS';
  const command = 'npm test PRIVATE';
  await connect({ ...fixture, project: primary(fixture) }, 'claude-code', '--metadata-only', '--checkout').end(lines([
    { type: 'system', subtype: 'init', session_id },
    { type: 'assistant', session_id, message: { content: [
      { type: 'tool_use', name: 'Bash', id: 'call', input: { command } },
    ] } },
    { type: 'user', session_id, message: { content: [
      { type: 'tool_result', tool_use_id: 'call', content: 'PRIVATE-OUTPUT' },
    ] } },
    { type: 'result', session_id, subtype: 'success', is_error: false },
  ]));
  await connect(fixture, 'codex', '--metadata-only', '--checkout').end(lines([
    { type: 'thread.started', thread_id: 'PRIVATE-FAILURE' },
    { type: 'turn.started' },
    { type: 'item.started', item: { id: 'command', type: 'command_execution', command } },
    { type: 'item.completed', item: { id: 'command', type: 'command_execution', status: 'denied', exit_code: 1 } },
    { type: 'turn.failed' },
  ]));
  const baselineData = await request(client.other + '/activity');
  const data = await request(client.root + '/activity');
  const subject = data.sessions[0].session.id;
  const baseline = baselineData.sessions[0].session.id;
  const focus = data.entries.find(row => row.event.outcome === 'denied').event.evidence;
  return { subject, baseline, focus };
}
