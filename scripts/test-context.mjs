import assert from 'node:assert/strict';
import { access, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { isolatedHome, put, seedResources } from './lib/fixtures.mjs';
import { binary } from './lib/worker.mjs';
import { withCli } from './lib/cli-fixture.mjs';

await isolatedHome(async fixture => {
  const { home, project } = fixture;
  await seedResources(fixture);
  await put(join(home, '.claude/plugins/marketplaces/other/docs/example.md'), '# Unrelated');
  const folder = join(project, '.agents/skills/demo');
  const md = join(folder, 'SKILL.md');
  await put(md, '# hi\n');
  const lock = { version: 2, skills: { demo: {
    source: 'studio/demo', sourceType: 'github',
    computedHash: '93c36952d8843b33e68ae970ebabcc03e1687c9bb0dd1ecaf357060318952f55',
  } } };
  const lockPath = join(project, 'skills-lock.json');
  await put(lockPath, lock);
  await withCli(fixture, async ({ request }) => {
    const [{ id }] = (await request('/api/projects')).projects;
    const context = '/api/agentbase/projects/' + id + '/context';
    const pins = context + '/pins';
    await request(context, { auth: false, status: 401 });
    await request(pins, { auth: false, status: 401, method: 'POST' });
    const result = await request(context);
    assert.equal(result.bundles.length, 6);
    assert.equal(result.documents.filter(d => d.status === 'parsed').length, 9);
    assert.equal(result.documents.find(d => d.path === 'memory-bank/context.md').revision, null);
    assert.deepEqual(result.bundles.filter(b => b.family === 'plugin').map(b => b.consumers[0]).sort(),
      ['claude-code', 'codex', 'cursor', 'gemini-cli', 'opencode']);
    await assert.rejects(access(join(home, '.skillhub/agentbase')), { code: 'ENOENT' });
    const skill = result.bundles.find(b => b.family === 'skill');
    assert.equal(skill.lockIntegrity, 'matched');
    assert.equal(skill.integrity, 'missing');
    if (!result.pinSupported) return;
    const change = { reference: skill.id, previous: null, approved: skill.digest };
    const send = (change, status, confirm = true) => request(pins, { method: 'POST', body: { confirm, change }, status });
    await send(change, 400, false);
    await send({ ...change, path: md }, 400);
    await send({ ...change, approved: undefined }, 400);
    await send({ ...change, reference: '0'.repeat(64) }, 404);
    await put(md, 'Another version');
    await send(change, 409);
    await put(md, '# hi\n');
    await send(change, 200);
    await send(change, 409);
    const previous = (await request(context)).bundles[0].pin;
    assert.equal(previous.digest, skill.digest);
    await put(join(folder, 'metadata.json'), { changed: true });
    const updated = (await request(context)).bundles[0];
    assert.equal(updated.lockIntegrity, 'matched');
    assert.equal(updated.integrity, 'mismatch');
    await send({ ...change, previous, approved: updated.digest }, 200);
    await send({ ...change, previous, approved: null }, 409);
    const latest = (await request(context)).bundles[0].pin;
    await send({ ...change, previous: latest, approved: null }, 200);
    assert.equal((await request(context)).bundles[0].integrity, 'missing');
    assert.equal(await readFile(md, 'utf8'), '# hi\n');
    assert.deepEqual(JSON.parse(await readFile(lockPath, 'utf8')), lock);
  }, { AGENTBASE_BIN: binary });
});
console.log('Context API passed for five plugin caches, nine documents and independent lock and pin changes.');
