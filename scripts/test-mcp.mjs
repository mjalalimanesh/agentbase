import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { grantPath, grantFixture, isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';

const mock = { AGENTBASE_MOCK_MCP: '1', AGENTBASE_BIN: binary, PRIVATE_PARENT: 'PRIVATE_VALUE' };
const privateCheck = result => assert.ok(!JSON.stringify(result).includes('PRIVATE'));
await isolatedHome(async fixture => {
  const { project, home } = fixture;
  const local = { command: 'fixture-never-run', args: ['PRIVATE_ARGUMENT'], env: { FIXTURE: 'PRIVATE_ENV' } };
  const remote = { type: 'http', url: 'https://example.invalid/PRIVATE?token=PRIVATE_TOKEN', headers: { Authorization: 'Bearer PRIVATE' } };
  const file = join(project, '.mcp.json');
  const configure = () => put(file, { mcpServers: { local, remote,
    failed: { type: 'http', url: 'https://example.invalid/failure' },
    disabled: { ...local, disabled: true },
    unsupported: { type: 'http', url: 'file:///PRIVATE' },
  } });
  await configure();
  const calls = async () => (await readFile(join(home, 'calls'), 'utf8').catch(() => '')).trim().split('\n').filter(Boolean);
  const oldStore = join(home, '.skillhub/mcp-auth.json');
  await put(oldStore, 'PRIVATE_LEGACY');
  let lastTicket;
  let lastId;
  await withCli(fixture, async ({ request }) => {
    const post = (path, body, status = 200) => request('/api/mcp/' + path, { method: 'POST', status, body });
    const preview = (id, action = 'tools', status) => post('review', { id, action }, status);
    const commit = (id, ticket, status) => post('tools', { id, ticket, confirm: true }, status);
    const all = await request('/api/mcp');
    privateCheck(all);
    const get = name => all.servers.find(s => s.name === name).id;
    const id = get('remote');
    assert.match(id, /^[a-f0-9]{64}$/);
    const projectId = (await request('/api/projects')).projects[0].id;
    await request('/api/agentbase/projects/' + projectId + '/health');
    await request('/api/mcp/review', { auth: false, method: 'POST', body: { id, action: 'tools' }, status: 401 });
    await request('/api/mcp/review', { headers: { origin: 'https://example.invalid' }, method: 'POST', body: { id, action: 'tools' }, status: 403 });
    await post('tools', { id }, 400);
    await commit(id, 'unknown-ticket', 409);
    await preview(get('unsupported'), 'tools', 403);
    await preview(get('disabled'), 'tools', 403);
    await preview(get('local'), 'authorize', 403);
    const unauthorized = await preview(id, 'authorize');
    await commit(id, unauthorized.ticket, 409);
    const stale = await preview(id);
    const key = '/api/mcp/auth/' + id;
    await request(key, { method: 'DELETE', body: {}, status: 400 });
    await request(key, { method: 'PUT', body: {}, status: 400 });
    const changed = await request(key, { method: 'PUT', body: { confirm: true, headers: { Authorization: 'PRIVATE_OVERRIDE' } } });
    assert.deepEqual(changed, { headerCount: 1, envCount: 0 });
    privateCheck(await request(key));
    await commit(id, stale.ticket, 409);
    const previewed = await preview(id);
    privateCheck(previewed);
    assert.equal(previewed.overrides, 1);
    assert.equal(previewed.server.origin, 'https://example.invalid');
    await post('tools', { id, ticket: previewed.ticket, confirm: true, env: {} }, 400);
    assert.deepEqual(await calls(), []);
    const auth = await preview(id, 'authorize');
    assert.equal((await post('oauth/start', { id, ticket: auth.ticket, confirm: true })).authorized, true);
    assert.deepEqual(await calls(), ['agentbase-http']);
    const result = await commit(id, previewed.ticket);
    assert.equal(result.origin, 'agentbase');
    assert.equal(result.action, 'tools');
    assert.ok(result.finishedAt >= result.startedAt);
    privateCheck(result);
    assert.equal(result.tools[0].name, 'fixture-tool');
    await commit(id, previewed.ticket, 409);
    assert.deepEqual(await calls(), ['agentbase-http', 'agentbase-http', 'list-tools']);
    const bad = get('failed');
    const failure = await commit(bad, (await preview(bad)).ticket);
    assert.ok(failure.error);
    privateCheck(failure);
    if (process.platform !== 'win32') {
      const command = get('local');
      const checked = await preview(command);
      privateCheck(checked);
      const execute = await commit(command, checked.ticket);
      assert.equal(execute.tools.length, 1);
      assert.deepEqual((await calls()).slice(-2), ['agentbase-stdio', 'list-tools']);
    }
    const prior = await calls();
    const old = await preview(id);
    remote.url = 'https://example.invalid/changed';
    await configure();
    await commit(id, old.ticket, 404);
    const fresh = (await request('/api/mcp')).servers.find(s => s.name === 'remote');
    assert.notEqual(fresh.id, id);
    assert.equal((await preview(fresh.id)).overrides, 0);
    lastId = fresh.id;
    lastTicket = (await preview(lastId)).ticket;
    await request('/api/mcp/auth/' + lastId, { method: 'PUT', body: { confirm: true, headers: { Authorization: 'PRIVATE' } } });
    await put(grantPath(home), []);
    // Removing the root also removes its server from discovery.
    assert.ok(!(await request('/api/mcp')).servers.some(server => server.id === lastId));
    await preview(lastId, 'tools', 404);
    assert.deepEqual(await calls(), prior);
    await grantFixture(home,fixture.projects);
  }, mock);
  await withCli(fixture, async ({ request }) => {
    assert.equal((await request('/api/mcp/auth/' + lastId)).headerCount, 0);
    await request('/api/mcp/tools', { method: 'POST', body: { id: lastId, ticket: lastTicket, confirm: true }, status: 409 });
  }, mock);
  assert.equal(await readFile(oldStore, 'utf8'), 'PRIVATE_LEGACY');
  const { review, consumeReview } = await import('../packages/backend/dist/services/mcp-review.js');
  const server = { id: lastId };
  const ticket = await review(server, 'tools', 1000);
  assert.equal(await consumeReview(server, 'tools', ticket.ticket, ticket.expires), false);
  const simultaneous = await review(server, 'tools');
  assert.deepEqual((await Promise.all([1, 2].map(() => consumeReview(server, 'tools', simultaneous.ticket)))).sort(), [false, true]);
});
console.log('MCP consent, passive review, mocked connections, restart and credential isolation passed.');
