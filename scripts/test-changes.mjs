import assert from 'node:assert/strict';
import { access, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { binary } from './lib/worker.mjs';
import { withCli } from './lib/cli-fixture.mjs';

if (process.platform === 'linux') await isolatedHome(async fixture => {
  const { home, project } = fixture;
  const shared = join(project, '.claude/settings.json');
  const local = join(project, '.claude/settings.local.json');
  const codex = join(project, '.codex/config.toml');
  const originals = ['{"spinnerTipsEnabled":true, "other":"PRIVATE"}', '{"showTurnDuration":false}', "web_search='live'\n"];
  const paths = [shared, local, codex];
  await Promise.all(paths.map((path, i) => put(path, originals[i])));
  const contents = () => Promise.all(paths.map(path => readFile(path, 'utf8')));
  await withCli(fixture, async ({ request }) => {
    const [{ id }] = (await request('/api/projects')).projects;
    const root = '/api/agentbase/projects/' + id + '/changes';
    for (const [method, suffix] of [['GET', ''], ['DELETE', ''], ['POST', '/apply'], ['POST', '/preview']]) {
      await request(root + suffix, { auth: false, status: 401, method });
    }
    const draft = { action: 'update', changes: [
      { kind: 'set', layer: 'project', key: 'disableAllHooks', value: true },
      { kind: 'unset', layer: 'project', key: 'spinnerTipsEnabled' },
      { kind: 'set', layer: 'local', key: 'showTurnDuration', value: true },
      { kind: 'codex', key: 'web_search', value: 'cached' },
    ] };
    const preview = (body, status) => request(root + '/preview', { method: 'POST', body, status });
    const apply = (draft, token, status, confirm = true) =>
      request(root + '/apply', { method: 'POST', body: { request: draft, token, confirm }, status });
    await preview({ ...draft, path: shared }, 400);
    await preview({ action: 'update', changes: [{ ...draft.changes[0], layer: 'user' }] }, 403);
    await preview({ action: 'update', changes: [draft.changes[0], draft.changes[0]] }, 422);
    assert.deepEqual((await request(root)).records, []);
    const plan = await preview(draft);
    assert.equal(plan.files.length, 3);
    assert.deepEqual(await contents(), originals);
    await assert.rejects(access(join(home, '.skillhub/agentbase')), { code: 'ENOENT' });
    await apply(draft, plan.token, 400, false);
    await apply({ ...draft, changes: draft.changes.slice(1) }, plan.token, 409);
    await put(shared, originals[0] + ' ');
    await apply(draft, plan.token, 409);
    await put(shared, originals[0]);
    const result = await apply(draft, (await preview(draft)).token);
    assert.equal(result.outcome, 'applied');
    assert.equal((await preview(draft)).files.length, 0);
    const { records } = await request(root);
    assert.equal(records.length, 1);
    assert.ok(![project, home, 'PRIVATE'].some(value => JSON.stringify([records, result, plan]).includes(value)));
    await put(local, '{"showTurnDuration":false,"manual":true}');
    const restore = { action: 'restore', id: records[0].id };
    const undo = await preview(restore);
    assert.deepEqual(undo.skipped, [{ destination: 'local', reason: 'diverged' }]);
    const recovered = await apply(restore, undo.token);
    assert.equal(recovered.reverts, records[0].id);
    assert.deepEqual(await contents(), [originals[0], '{"showTurnDuration":false,"manual":true}', originals[2]]);
    const remove = (confirm, status) => request(root, { method: 'DELETE', body: { confirm, id: records[0].id }, status });
    await remove(false, 400);
    assert.equal((await request(root)).records.length, 2);
    await remove(true);
    assert.equal((await request(root)).records.length, 1);
  }, { AGENTBASE_BIN: binary });
});
console.log('Change set API passed for confirmation, stale review, idempotence, partial recovery and deletion.');
