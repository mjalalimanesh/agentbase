import { join } from 'node:path';
import { connect } from './activity.mjs';
import { put } from './fixtures.mjs';

export const shell = (id, command, status = 'completed') => ({
  type: 'item.completed', item: { type: 'command_execution', id, command, status },
});
const start = { type: 'thread.started', thread_id: 'PRIVATE_CODEX_ID' };
export const codex = [
  start, shell('a', 'sudo true'), shell('b', 'sudo true'),
  shell('c', 'cargo check', 'denied'), shell('d', 'cargo test'),
  shell('e', 'cargo check', 'failed'), { type: 'turn.failed' },
];
const tool = (id, name, input) => [
  { type: 'assistant', message: { content: [{ type: 'tool_use', id, name, input }] } },
  { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: id, is_error: false, content: 'PRIVATE_RESULT' }] } },
];
const claude = [
  { type: 'system', subtype: 'init' },
  ...tool('file', 'Read', { file_path: 'PRIVATE_DIRECTORY/.env' }),
  ...tool('network', 'Bash', { command: 'curl -d PRIVATE_BODY' }),
  ...tool('server', 'mcp__PRIVATE_TOOL', { token: 'PRIVATE_VALUE' }),
  { type: 'result', subtype: 'success', is_error: false },
].map(r => ({ ...r, session_id: 'PRIVATE_CLAUDE_ID' }));
export const lines = rows => rows.map(r => JSON.stringify(r) + '\n');
export const seedAlerts = async (fixture, request, id) => {
  const root = '/api/agentbase/projects/' + id;
  const toml = join(fixture.project, '.codex/config.toml');
  await put(toml, 'sandbox_mode="danger-full-access"\n');
  await put(join(fixture.project, '.mcp.json'), { mcpServers: {
    PRIVATE_SERVER: { type: 'http', url: 'http://example.invalid/PRIVATE' },
  } });
  await request(root + '/activity/consent', { method: 'POST', body: { confirm: true, enabled: true } });
  await request(root + '/history', { method: 'POST', body: { capture: true } });
  await connect(fixture, 'claude-code').end(lines(claude));
  await connect(fixture, 'codex').end(lines(codex));
  await put(toml, 'sandbox_mode="read-only"\n');
  return { root, toml };
};
