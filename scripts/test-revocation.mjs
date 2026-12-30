import assert from 'node:assert/strict';
import { rename } from 'node:fs/promises';
import { join } from 'node:path';
import { connect, untilActivity } from './lib/activity.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { grantPath, grantFixture, isolatedHome, put } from './lib/fixtures.mjs';
import { binary } from './lib/worker.mjs';

if (process.platform === 'linux') await isolatedHome(async fixture => {
  await withCli(fixture, async ({ request }) => {
    const { projects: [{ id }] } = await request('/api/projects');
    const endpoint = '/api/agentbase/projects/' + id + '/activity';
    const view = () => request(endpoint);
    const allow = (enabled, connections = false) => request(endpoint + '/consent', {
      method: 'POST', body: { enabled, connections, confirm: true },
    });
    const begin = thread_id => JSON.stringify({ type: 'thread.started', thread_id }) + '\n';
    const partial = '{"payload":"PRIVATE-RUNTIME-TEXT';
    await allow(true, true);
    const silent = connect(fixture, 'codex');
    const split = connect(fixture, 'codex', '--metadata-only', '--checkout');
    const long = connect(fixture, 'codex');
    const hook = connect(fixture, 'claude-hook');
    silent.feed([begin('idle')]);
    split.feed([begin('partial'), partial]);
    await long.flush([begin('long'), partial, 'x'.repeat(1100000)]);
    await hook.flush([partial, 'x'.repeat(700000)]);
    await untilActivity(view, 3);
    await allow(false);
    await allow(true, true);
    // Leave the write ends open. Stopping must not require a line or EOF.
    await Promise.all([silent.waitForStop(2), split.waitForStop(2), long.waitForStop(2), hook.waitForStop(1)]);
    assert.equal((await view()).entries.length, 3);

    const context = connect(fixture, 'codex', '--metadata-only', '--checkout');
    context.feed([begin('extra')]);
    await untilActivity(view, 4);
    await allow(true, false);
    await context.waitForStop(2);
    assert.equal((await view()).entries.length, 4);

    const moving = connect(fixture, 'codex');
    moving.feed([begin('moving')]);
    await untilActivity(view, 5);
    const moved = join(fixture.projects, 'moved');
    await rename(fixture.project, moved);
    await moving.waitForStop(2);
    await rename(moved, fixture.project);

    const reader = connect(fixture, 'codex');
    reader.feed([begin('untrusted')]);
    await untilActivity(view, 6);
    const trust = grantPath(fixture.home);
    await put(trust, []);
    await reader.waitForStop(2);
    await request(endpoint, { status: 403 });
    await grantFixture(fixture.home, fixture.projects);
    const final = await view();
    assert.equal(final.entries.length, 6);
    assert.ok(final.entries.every(e => e.event.kind === 'started'));
    assert.ok(!JSON.stringify(final).includes('PRIVATE'));
  }, { AGENTBASE_BIN: binary });
  console.log('Linux idle, partial, oversized, hook and moved-project readers stopped on grant or trust changes before EOF.');
});
