import assert from 'node:assert/strict';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';
import { post, worktreeFiles, worktreeClient, worktreeSessions } from './lib/worktrees.mjs';

if (process.platform === 'linux') await isolatedHome(async fixture => {
  await worktreeFiles(fixture);
  const env = { AGENTBASE_BIN: binary };
  let selection;
  await withCli(fixture, async ({ request }) => {
    const { projects } = await request('/api/projects');
    const client = worktreeClient(fixture, request, projects);
    const { id, peer, root, other, save, context, check } = client;
    const unrelated = projects.find(p => p.name === 'unrelated').id;
    const capture = root + '/history/worktree';
    const operation = root + '/activity/worktrees';
    for (const path of [capture, operation]) {
      await request(path, { auth: false, ...post({},401) });
      await request(path, { headers: { origin: 'https://foreign.invalid' }, ...post({},403) });
    }
    await save(id,403);
    await context(id);
    await context(peer);
    await request(capture, post({ capture: true },400));
    for (const project of [id, peer]) {
      const { snapshot } = await save(project);
      assert.ok(snapshot.comparable);
      assert.equal(snapshot.id,1);
    }
    selection = await worktreeSessions(fixture, request, client);
    const { subject, baseline, focus } = selection;
    const options = await check({ subject });
    assert.equal(options.length,1);
    assert.deepEqual(Object.keys(options[0]).sort(),['gaps','id','lastAt','runtime']);
    assert.equal(options[0].id,baseline);
    await check({ subject, confirm: false },400);
    await check({ subject, peer: fixture.project },400);
    await check({ subject, focus },400);
    await check({ subject, peer: id },403);
    await check({ subject, peer: unrelated },403);
    await check({ subject, baseline, peer: unrelated },403);
    await check({ subject: baseline, baseline: subject },403);
    await check({ ...selection, focus: 'c'.repeat(64) },422);
    await request(root + '/activity/investigate',post(selection,404));
    const data = await check(selection);
    assert.equal(data.alignment,'sameCategory');
    assert.equal(data.lead,'denied');
    assert.equal(data.baseline.runtime,'claude-code');
    assert.equal(data.subject.runtime,'codex');
    assert.equal(data.comparison.permissionChanges.length,2);
    assert.ok(data.comparison.permissionChanges.every(r => !r.reviewExpansion));
    assert.equal(data.comparison.changes.length,1);
    assert.equal(data.comparison.changes[0].kind,'contentChanged');
    assert.equal(data.worktrees.baselineProject,(await request(other + '/inventory')).inventory.workspace.projectId);
    assert.equal(data.worktrees.subject,(await request(root + '/activity')).sessions[0].origin.worktreeId);
    assert.match(data.summary,/baseline [a-f0-9]+ #1 and selected [a-f0-9]+ #1/);
    assert.ok(!JSON.stringify(data).includes('PRIVATE'));
    assert.ok(!JSON.stringify(data).includes(fixture.root));
  },env);
  await withCli(fixture, async ({ request }) => {
    const { projects } = await request('/api/projects');
    const { peer, root, other, context, check } = worktreeClient(fixture,request,projects);
    assert.ok((await check(selection)).comparison);
    await request(root + '/history',{ method: 'DELETE', body: { through: 1, confirm: true } });
    assert.equal((await check(selection)).comparison,null);
    await context(peer,false);
    await check(selection,403);
    assert.equal((await request(other + '/history'))[0].comparable,false);
    await context(peer);
    assert.deepEqual(await check({ subject: selection.subject }),[]);
    await check(selection,403);
    await put(join(fixture.home,'.skillhub/trusted-dirs.json'),[]);
    await check(selection,403);
  },env);
  console.log('Worktree API passed for explicit selection, cross-runtime evidence, authentication, scope, expiry of grants and deletion.');
});
