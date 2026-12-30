import assert from 'node:assert/strict';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';
import { connect, hook, seedDelegation, source } from './lib/activity.mjs';

if (process.platform !== 'win32') await isolatedHome(async fixture => {
  const other = join(fixture.projects, 'linked');
  const dot = join(other, '.git');
  const data = join(fixture.project, '.git/worktrees/linked');
  await put(join(fixture.project,'.git/HEAD'),'ref: refs/heads/PRIVATE-main\n');
  await put(dot, 'gitdir: ' + data + '\n');
  await put(join(data, 'gitdir'), dot + '\n');
  await put(join(data, 'HEAD'), 'ref: refs/heads/PRIVATE-linked\n');
  await put(join(other, 'package.json'), {});
  const second = { ...fixture, project: other };
  let primary, secondary;
  const stream = (f, code, option = '--checkout') =>
    connect(f, 'codex', '--metadata-only', option).end(source('codex-ok'), code);
  await withCli(fixture, async ({ request }) => {
    const { projects } = await request('/api/projects');
    const select = path => '/api/agentbase/projects/' + projects.find(p => p.path === path).id + '/activity';
    primary = select(fixture.project);
    secondary = select(other);
    const consent = (path, connections, status = 200, enabled = true) => request(path + '/consent', {
      method: 'POST', body: { enabled, connections, confirm: true }, status,
    });
    await consent(primary, 'true', 400);
    await consent(primary, true, 400, false);
    await consent(primary, false);
    await hook(fixture,'SessionStart',{},1);
    await stream(fixture,2);
    await stream(fixture,2,'--source-pid');
    assert.equal((await request(primary)).entries.length,0);
    await consent(primary,true);
    await consent(secondary,true);
    await hook(fixture, 'SessionStart', { cwd: other }, 1);
    await hook(fixture, 'SubagentStart', {}, 1);
    await hook(fixture, 'Notification', { notification_type: 'unsupported' });
    await hook(fixture, 'SessionStart', { session_id: '' }, 1);
    assert.equal((await request(primary)).entries.length,0);
    await Promise.all([stream(fixture,0),stream(second,0),seedDelegation(fixture),seedDelegation(second)]);
    const [a, b] = await Promise.all([request(primary),request(secondary)]);
    for (const { sessions, entries } of [a,b]) {
      assert.equal(sessions.length,3);
      const parent = sessions.find(s => s.status === 'waiting');
      const child = sessions.find(s => s.session.parentId);
      const run = sessions.find(s => s.source === 'codexJson');
      assert.equal(child.session.parentId,parent.session.id);
      assert.equal(child.failedTools,1);
      assert.equal(child.status,'unknown');
      assert.equal(run.status,'completed');
      assert.ok(parent.origin.branch && run.origin.worktreeId);
      assert.deepEqual(parent.origin,run.origin);
      assert.equal(parent.origin.process,null);
      assert.ok(!JSON.stringify({sessions,entries}).includes('PRIVATE'));
      assert.ok(!JSON.stringify({sessions,entries}).includes(fixture.root));
    }
    assert.ok(!a.sessions.some(x => b.sessions.some(y => x.session.id === y.session.id
      || x.origin.worktreeId === y.origin.worktreeId || x.origin.branch === y.origin.branch)));
    const child = a.sessions.find(s => s.session.parentId);
    const find = () => request(primary + '/investigate', { method: 'POST', body: { subject: child.session.id } });
    assert.equal((await find()).subject.parent, child.session.parentId);
    const first = a.entries.find(e => e.event.session.id === child.session.parentId && e.event.kind === 'started');
    await request(primary, { method: 'DELETE', body: { through: first.id, confirm: true } });
    assert.equal((await find()).subject.unresolvedParent,true);
    await hook(fixture,'Notification',{ notification_type: 'idle_prompt' });
    assert.ok((await request(primary)).sessions.some(s => s.status === 'idle'));
    await Promise.all(Array.from({length:8}, (_,i) => hook(fixture,'PreToolUse',{
      tool_use_id: 'PRIVATE-'+i, tool_name: 'Read', tool_input: { file_path: 'PRIVATE' },
    })));
    const current = await request(primary);
    const parent = current.sessions.find(s => s.session.id === child.session.parentId);
    assert.equal(parent.hasStart,false);
    assert.equal(parent.status,'running');
    assert.equal(parent.events,11);
    assert.equal(parent.conflict,false);
    assert.equal(new Set(current.entries.filter(e => e.event.session.id === parent.session.id
      && e.event.kind === 'toolStarted').map(e => e.event.invocationId)).size,8);
    await hook(fixture,'PermissionRequest',{ tool_input:{ command:'PRIVATE' } },1);
    await hook(fixture,'PermissionRequest',{ tool_name:'mcp__PRIVATE_TOOL', tool_input:{ command:'PRIVATE' } });
    const requestEvent = (await request(primary)).entries[0].event;
    assert.equal(requestEvent.kind,'permissionRequest');
    assert.equal(requestEvent.tool,'mcp');
    assert.equal(requestEvent.invocationId,null);
    assert.ok(!JSON.stringify(requestEvent).includes('PRIVATE'));
    await consent(primary,false);
    await hook(fixture,'PermissionRequest',{ tool_name:'Read' },1);
    await hook(fixture,'SessionStart',{},1);
    assert.ok((await request(primary)).sessions.some(s => s.disconnected));
  }, { AGENTBASE_BIN:binary });
  // The HTTP host can be offline. Deliveries from a separately consented
  // reader survive the restart without requiring an AgentBase daemon.
  const call = { tool_name:'Bash',tool_use_id:'PRIVATE-tool',tool_input:{ command:'echo PRIVATE' } };
  await hook(second, 'PermissionDenied', call);
  await hook(second, 'PostToolUse', { ...call,tool_use_id:'PRIVATE-2' });
  await hook(second,'Notification',{ notification_type:'idle_prompt' });
  await withCli(fixture, async ({request}) => {
    const retained = await request(secondary);
    assert.equal(retained.entries[0].event.kind,'idle');
    assert.equal(retained.entries[1].event.outcome,'succeeded');
    assert.equal(retained.entries[2].event.outcome,'denied');
    assert.ok(retained.sessions.some(s => s.status === 'idle'));
    assert.ok(!JSON.stringify(retained).includes('PRIVATE'));
    assert.equal((await request(primary)).consent.connections,false);
    console.log('Hook consent, linked worktrees, concurrent subagent evidence, parent loss and offline deliveries passed.');
  }, { AGENTBASE_BIN:binary });
});
