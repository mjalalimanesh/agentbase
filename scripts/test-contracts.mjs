import assert from 'node:assert/strict';
import { once } from 'node:events';
import { readFile, stat } from 'node:fs/promises';
import { get } from 'node:http';
import { join } from 'node:path';
import { WebSocket } from 'ws';
import { isolatedHome, seedResources, seedSkills } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';

await isolatedHome(async fixture => {
  const { home, project } = fixture;
  await seedSkills(fixture);
  await seedResources(fixture);
  await withCli(fixture, async ({ base, request, token }) => {
    const publicGet = path => request(path, { auth: false });
    assert.equal((await publicGet('/api/health')).status, 'ok');
    await request('/api/auth/token', { auth: false, status: 403 });
    if (process.platform !== 'win32') {
      assert.equal((await stat(join(home, '.skillhub'))).mode & 0o777, 0o700);
      assert.equal((await stat(join(home, '.skillhub/token'))).mode & 0o777, 0o600);
    }
    const [pinned] = await once(get(base + '/api/health', { headers: { Host: 'example.invalid' } }), 'response');
    assert.equal(pinned.statusCode, 403);
    pinned.resume();
    for (const path of ['agents', 'skills?scope=global', 'config', 'mcp', 'projects', 'instructions', 'memories', 'installed-plugins']) {
      assert.deepEqual(await request('/api/' + path, { auth: false, status: 401 }), { error: 'Unauthorized' });
    }
    await request('/api/agents', { headers: { 'x-skillhub-token': 'invalid' }, status: 401 });
    await request('/api/unknown', { status: 404 });
    await request('/api/agents/unknown/skills', { status: 404 });
    await request('/api/memories/content', { status: 400 });
    await request('/api/instructions/content?path=' + encodeURIComponent(join(fixture.root, 'untrusted.md')), { status: 403 });

    const { projects, total } = await request('/api/projects');
    assert.equal(total, 1);
    const [{ id, path }] = projects;
    assert.equal(path, project);
    const spa = await fetch(base + '/projects/' + id);
    assert.equal(spa.status, 200);
    assert.match(await spa.text(), /id="root"/);
    const agents = (await request('/api/agents')).agents;
    assert.equal(agents.length, 18);
    const { skills } = await request('/api/skills?scope=project');
    assert.ok(skills.every(s => s.projectId === id));
    assert.equal(new Set(skills.filter(s => s.name === 'example').map(s => s.agentId)).size, agents.length);
    const skill = '/api/agents/claude-code/skills/example';
    assert.match((await request(skill)).content, /Global copy/);
    assert.match((await request(skill + '?project=' + id)).content, /Project copy/);
    const { files } = await request(skill + '/files?project=' + id);
    assert.ok(files.some(f => f.name === 'SKILL.md' && !f.isBinary));
    const { plugins } = await request('/api/installed-plugins');
    assert.equal(plugins.length, 5);
    for (const family of ['memories', 'instructions']) {
      const rows = (await request('/api/' + family + '?project=' + id))[family];
      assert.ok(rows.length > 0 && rows.every(r => r.projectId === id));
      const { content } = await request('/api/' + family + '/content?path=' + encodeURIComponent(rows[0].path));
      assert.equal(content, 'Fixture text');
    }
    const { servers } = await request('/api/mcp?agent=codex');
    assert.deepEqual(servers.map(s => s.transport), ['stdio', 'http']);
    assert.equal(servers[1].projectId, id);
    await request('/api/mcp/tools', { method: 'POST', body: { id: 'missing' }, status: 404 });
    const calls = join(home, 'calls');
    await assert.rejects(readFile(calls), { code: 'ENOENT' });
    assert.equal((await request('/api/skills/search?q=test')).skills[0].installs, 1200);
    assert.equal((await request('/api/skills/trending')).skills[0].slug, 'fixture');
    assert.equal((await request('/api/skills/curated')).skills[0].name, 'fixture');
    assert.equal(await readFile(calls, 'utf8'), 'find\nfind\ncurated\n');

    const wsUrl = base.replace('http:', 'ws:') + '/ws';
    const denied = new WebSocket(wsUrl + '?token=invalid');
    await once(denied, 'error', { signal: AbortSignal.timeout(5000) });
    const client = new WebSocket(wsUrl, { origin: base });
    client.on('open', () => client.send(token));
    const events = [];
    client.on('message', data => events.push(JSON.parse(data)));
    try {
      await once(client, 'message', { signal: AbortSignal.timeout(5000) });
      assert.equal(events[0].type, 'connected');
      const body = { agents: ['deepseek-harness'], skill: 'native-dsh' };
      await request('/api/skills/remove', { method: 'POST', body });
      if (events.length < 3) await once(client, 'message', { signal: AbortSignal.timeout(5000) });
      assert.deepEqual(events.map(e => e.type), ['connected', 'remove', 'done']);
      assert.equal(events[2].progress, 100);
      assert.equal(events[2].skill, body.skill);
    } finally {
      client.terminate();
    }
  });
  console.log('Isolated CLI, authentication, SPA, projects, configuration resources, store and WebSocket checks passed.');
});
