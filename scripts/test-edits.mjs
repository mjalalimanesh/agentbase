import assert from 'node:assert/strict';
import { readFile, stat, symlink } from 'node:fs/promises';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';

if (process.platform === 'linux') {
  await isolatedHome(async fixture => {
    const { project, home } = fixture;
    const file = join(project, '.claude/settings.local.json');
    const original = '{"showTurnDuration":true, "private":"NEVER-EXPORT"}\r\n';
    await put(file, original);
    const alias = join(project, 'CLAUDE.md');
    await symlink(file, alias);
    await withCli(fixture, async ({ request, token }) => {
      const id = (await request('/api/projects')).projects[0].id;
      const root = '/api/agentbase/projects/' + id + '/settings';
      const preview = (edit, status) => request(root + '/preview', { method: 'POST', body: { edit }, status });
      const apply = (edit, token, status, confirm = true) =>
        request(root + '/apply', { method: 'POST', body: { edit, token, confirm }, status });
      const backups = () => request(root + '/backups');
      const edit = { operation: 'set', layer: 'local', key: 'showTurnDuration', value: false };
      for (const [method, suffix] of [['GET', ''], ['GET', '/backups'], ['DELETE', '/backups'],
        ['POST', '/preview'], ['POST', '/apply']]) {
        await request(root + suffix, { auth: false, method, status: 401 });
      }
      for (const path of [file, alias]) {
        for (const route of ['/api/memories/content', '/api/instructions/content']) {
          await request(route + '?path=' + encodeURIComponent(path), { status: 403 });
          await request(route, { method: 'PUT', body: { path, content: 'blocked' }, status: 403 });
        }
      }
      await preview({ ...edit, path: file }, 400);
      await preview({ ...edit, layer: 'user' }, 403);
      await preview({ ...edit, value: 'false' }, 400);
      await preview({ ...edit, key: 'permissions' }, 400);
      const first = await preview(edit);
      assert.deepEqual(first.delta, { kind: 'setting', key: 'showTurnDuration', before: true, after: false });
      assert.deepEqual(await backups(), []);
      await assert.rejects(stat(join(home, '.skillhub/agentbase')), { code: 'ENOENT' });
      await apply(edit, first.token, 400, false);
      await apply(edit, '0'.repeat(64), 409);
      assert.equal(await readFile(file, 'utf8'), original);
      await put(file, original + ' ');
      await apply(edit, first.token, 409);
      assert.equal(await readFile(file, 'utf8'), original + ' ');
      const current = await preview(edit);
      const saved = await apply(edit, current.token);
      assert.deepEqual(await backups(), [saved]);
      assert.equal(await readFile(file, 'utf8'), original.replace('true', 'false') + ' ');
      const restore = { operation: 'restore', layer: 'local', backup: saved.id };
      const undo = await preview(restore);
      assert.equal(undo.restore, true);
      assert.ok(![token, 'NEVER-EXPORT', home, project].some(value =>
        JSON.stringify([first, saved, undo]).includes(value)));
      await apply(restore, undo.token);
      assert.equal(await readFile(file, 'utf8'), original + ' ');
      await preview(restore, 409);
      const remove = (confirm, status) => request(root + '/backups',
        { method: 'DELETE', body: { id: saved.id, confirm }, status });
      await remove(false, 400);
      assert.equal((await backups()).length, 2);
      await remove(true);
      assert.equal((await backups()).length, 1);
      await put(join(home, '.skillhub/trusted-dirs.json'), []);
      await preview(edit, 403);
      await apply(edit, first.token, 403);
    }, { AGENTBASE_BIN: binary });
  });
  console.log('Reviewed settings edit, stale preview, exact restore and private recovery checks passed.');
}
