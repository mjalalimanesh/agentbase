import assert from 'node:assert/strict';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';
import { connect } from './lib/activity.mjs';
import { codex, lines, seedAlerts } from './lib/inbox.mjs';

if (process.platform !== 'win32') await isolatedHome(async fixture => {
  const overview = '/api/agentbase/inbox';
  const preview = '/api/agentbase/notices';
  const opts = { AGENTBASE_BIN: binary };
  let id;
  let notices;
  await put(join(fixture.projects, 'other/package.json'), {});
  await withCli(fixture, async ({ request }) => {
    const { projects } = await request('/api/projects');
    id = projects.find(p => p.path === fixture.project).id;
    const path = i => '/api/agentbase/projects/' + i + '/inbox';
    const other = path(projects.find(p => p.id !== id).id);
    const inbox = path(id);
    for (const endpoint of [overview, inbox, preview]) {
      await request(endpoint, { auth: false, status: 401 });
      await request(endpoint, { headers: { origin: 'https://example.invalid' }, status: 403 });
    }
    const post = (change, status, confirm = true, target = inbox) =>
      request(target, { method: 'POST', body: { change, confirm }, status });
    await request(inbox, { method: 'POST', auth: false, status: 401 });
    const empty = await request(inbox);
    assert.deepEqual(await request(preview), { enabled: true, keys: [] });
    assert.equal(empty.enabled, false);
    assert.equal(empty.summary.total, 0);
    await seedAlerts(fixture, request, id);
    const report = await request(inbox);
    const { groups, summary } = report;
    assert.equal(summary.notifications, 0);
    assert.ok(summary.failed >= 1 && summary.blocked >= 1 && summary.security >= 3 && summary.milestones === 1);
    assert.ok(groups.some(g => g.rule === 'possibleExposure' && g.examples[0].related));
    assert.ok(groups.some(g => g.rule === 'possibleBypass'));
    const mcp = groups.find(g => g.rule === 'mcpConcern');
    assert.equal(mcp.issue.check, 'cleartext');
    assert.equal(mcp.runtime, 'claude-code');
    assert.equal(mcp.snapshotId, 1);
    assert.equal(mcp.confidence, 'low');
    assert.ok(groups.some(g => g.rule === 'unrestrictedCommand' && g.snapshotId === 1));
    assert.ok(!groups.some(g => g.rule === 'configuration' && g.issue.check === 'unrestrictedSandbox'));
    const alert = groups.find(g => g.rule === 'privilegeRequest');
    assert.equal(alert.count, 2);
    const change = { action: 'review', id: alert.id, stamp: alert.stamp, decision: { mode: 'acknowledge' } };
    await post(change, 400, false);
    await post(change, 409, true, other);
    assert.equal((await request(other)).groups.length, 0);
    await post({ ...change, extra: 'PRIVATE' }, 400);
    await post({ ...change, decision: { mode: 'except', duration: 'forever' } }, 400);
    const result = await post(change);
    assert.equal(result.summary.open, summary.open - 1);
    await post(change, 409);
    const settings = { action: 'preferences', stamp: report.preferenceStamp,
      preferences: { ...report.preferences, enabled: true, experimental: true } };
    await post({ ...settings, preferences: { ...settings.preferences, quiet: { start: 0, end: 0 } } }, 422);
    const active = await post(settings);
    assert.ok(active.summary.notifications > 0);
    await post(settings, 409);
    const digest = (await request(overview)).projects.find(p => p.id === id).inbox;
    notices = digest.notifications;
    assert.deepEqual(await request(preview), { enabled: true, keys: notices });
    assert.ok(notices.length > 0 && notices.every(n => /^[0-9a-f]{64}$/.test(n)));
    for (const value of ['PRIVATE', fixture.root, '.env', 'example.invalid', 'curl']) {
      assert.ok(!JSON.stringify([report, active, digest]).includes(value));
    }
  }, opts);
  await withCli(fixture, async ({ request }) => {
    const base = '/api/agentbase/projects/' + id;
    await connect(fixture, 'codex').end(lines(codex));
    const digest = (await request(overview)).projects.find(p => p.id === id).inbox;
    assert.deepEqual(digest.notifications, notices);
    assert.deepEqual(await request(preview), { enabled: true, keys: notices });
    const refreshed = await request(base + '/inbox');
    assert.equal(refreshed.groups.find(g => g.rule === 'privilegeRequest').review.state, 'acknowledged');
    const through = (await request(base + '/activity')).entries[0].id;
    await request(base + '/activity', { method: 'DELETE', body: { through, confirm: true } });
    assert.ok((await request(base + '/inbox')).groups.every(g => g.rule === 'configuration'));
    assert.deepEqual((await request(overview)).projects.find(p => p.id === id).inbox.notifications, []);
    await put(join(fixture.home, '.skillhub/trusted-dirs.json'), []);
    await request(base + '/inbox', { status: 403 });
    assert.equal((await request(overview)).projects.length, 0);
  }, opts);
});
console.log('Inbox authorization, reviewed findings, notification privacy, replay, deletion and isolation passed.');
