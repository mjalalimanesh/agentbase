import assert from 'node:assert/strict';
import { stat } from 'node:fs/promises';
import { join } from 'node:path';
import { bundle, isolatedHome, put, seedSkills } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';

const active = { AGENTBASE_BIN: binary };
const projectPath = async request => '/api/agentbase/projects/' + (await request('/api/projects')).projects[0].id;

await isolatedHome(async fixture => {
  const { home, project } = fixture;
  await seedSkills(fixture);
  await withCli(fixture, async ({ request }) => {
    const path = await projectPath(request);
    assert.deepEqual(await request(path + '/inventory'), { enabled: false });
    await request(path + '/history', { status: 503 });
  });
  await withCli(fixture, async ({ request }) => {
    const path = await projectPath(request);
    const failed = await request(path + '/inventory', { status: 503 });
    assert.ok(!JSON.stringify(failed).includes(fixture.root));
    assert.ok((await request('/api/skills')).total > 0);
  }, { AGENTBASE_BIN: join(fixture.root, 'missing-worker') });

  await withCli(fixture, async ({ request, token, base }) => {
    const path = await projectPath(request);
    for (const [method, suffix] of [['GET', '/inventory'], ['GET', '/health'], ['GET', '/history'], ['POST', '/history'],
      ['POST', '/history/compare'], ['DELETE', '/history']]) {
      await request(path + suffix, { method, auth: false, status: 401 });
    }
    const inventory = path + '/inventory';
    await request(inventory, { headers: { origin: 'https://example.invalid' }, status: 403 });
    await request(inventory, { headers: { 'x-skillhub-token': 'invalid' }, status: 401 });
    await request('/api/agentbase/projects/nonexistent/inventory', { status: 404 });
    const response = await fetch(base + inventory, { headers: { 'x-skillhub-token': token } });
    assert.equal(response.headers.get('cache-control'), 'no-store');
    const result = await response.json();
    assert.equal(result.enabled, true);
    assert.ok(!JSON.stringify(result).includes(token));
    assert.ok(!JSON.stringify(result).includes(fixture.root));
    assert.equal(result.inventory.skills.length, 10);
    // A foreground scan can coincide with background polls and a second tab.
    const requests = [inventory, path + '/health', path + '/hooks', path + '/settings'];
    const burst = await Promise.all(Array.from({ length: 12 }, (_, i) => request(requests[i % requests.length])));
    for (const i of [0, 4, 8]) assert.deepEqual(burst[i].inventory.skills, result.inventory.skills);
    await put(join(project, '.mcp.json'), { mcpServers: {
      PRIVATE_SERVER: { type: 'http', url: 'http://example.invalid/PRIVATE_ADDRESS', headers: { Authorization: 'Bearer PRIVATE_VALUE' } },
    } });
    const health = await request(path + '/health');
    for (const name of ['credential', 'cleartext', 'brokenLink']) assert.ok(health.findings.some(f => f.check === name));
    assert.ok(!JSON.stringify(health).includes('PRIVATE'));
    assert.ok(!JSON.stringify(health).includes('example.invalid'));
    assert.ok(!JSON.stringify(health).includes(token));
    await request(path + '/health', { headers: { origin: 'https://example.invalid' }, status: 403 });
    await assert.rejects(stat(join(home, '.skillhub/agentbase')), { code: 'ENOENT' });
    if (!result.historySupported) return;
    const history = path + '/history';
    assert.deepEqual(await request(history), []);
    await request(history, { method: 'POST', body: {}, status: 400 });
    const first = await request(history, { method: 'POST', body: { capture: true } });
    assert.equal(first.snapshot.resources, 10);
    await bundle(join(project, '.pi/skills/example'), 'PRIVATE FIXTURE');
    await bundle(join(project, '.pi/skills/extra'), 'Additional skill');
    const changed = await request(history + '/compare', { method: 'POST', body: { from: first.snapshot.id } });
    assert.deepEqual(changed.changes.map(c => c.kind).sort(), ['contentChanged', 'newlyObserved']);
    assert.ok(changed.incomplete);
    assert.ok(!JSON.stringify(changed).includes('PRIVATE FIXTURE'));
    assert.equal((await request(history)).length, 1, 'a preview must not save a snapshot');
    await request(history, { method: 'POST', body: { capture: true } });
  }, active);
  if (process.platform !== 'win32') {
    await withCli(fixture, async ({ request }) => {
      const path = await projectPath(request);
      const history = path + '/history';
      const snapshots = await request(history);
      assert.equal(snapshots.length, 2);
      const [newer, older] = snapshots;
      const compare = body => request(history + '/compare', { method: 'POST', body });
      assert.equal((await compare({ from: older.id, to: newer.id })).changes.length, 2);
      assert.deepEqual((await compare({ from: newer.id })).changes, []);
      await request(history, { method: 'DELETE', body: { through: older.id }, status: 400 });
      const erase = through => request(history, { method: 'DELETE', body: { through, confirm: true } });
      assert.equal((await erase(older.id)).deleted, 1);
      assert.deepEqual(await request(history), [newer]);
      await request(history + '/compare', { method: 'POST', body: { from: older.id }, status: 404 });
      assert.equal((await erase(newer.id)).deleted, 1);
      assert.deepEqual(await request(history), []);
      await put(join(home, '.skillhub/trusted-dirs.json'), []);
      await request(path + '/inventory', { status: 403 });
    }, active);
  }
});
console.log('Authenticated Rust inventory, fallback, retention, restart and deletion contracts passed.');
