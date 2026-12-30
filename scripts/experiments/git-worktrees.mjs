// Optional Linux integration check. Git creates only disposable empty
// checkouts. AgentBase itself never executes Git or reads repository config.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { isolatedHome } from '../lib/fixtures.mjs';
import { withCli } from '../lib/cli-fixture.mjs';
import { binary } from '../lib/worker.mjs';
import { configure, primary, worktreeClient, worktreeSessions } from '../lib/worktrees.mjs';

if (process.platform === 'linux') await isolatedHome(async scratch => {
  const fixture = { ...scratch, project: join(scratch.projects,'sibling workspace') };
  const main = primary(fixture);
  const git = (...args) => execFileSync('git',[
    '-c','core.hooksPath=/dev/null','-c','user.name=Local Fixture','-c','user.email=fixture@example.invalid', ...args,
  ],{
    cwd: fixture.projects,
    env: { HOME:fixture.home, PATH:'/usr/bin:/bin', GIT_CONFIG_NOSYSTEM:'1', GIT_CONFIG_GLOBAL:'/dev/null',
      GIT_TERMINAL_PROMPT:'0', LANG:'C' },
    timeout:10000, stdio: 'pipe',
  });
  git('init','--quiet','--initial-branch=main','--template=',main);
  git('-C',main,'commit','--quiet','--allow-empty','-m','Temporary fixture');
  git('-C',main,'worktree','add','--quiet','-b','feature',fixture.project);
  await configure(fixture);
  await withCli(fixture,async ({ request }) => {
    const { projects } = await request('/api/projects');
    const client = worktreeClient(fixture,request,projects);
    for (const id of [client.id,client.peer]) {
      await client.context(id);
      await client.save(id);
    }
    const selection = await worktreeSessions(fixture,request,client);
    const review = await client.check(selection);
    assert.equal(review.lead,'denied');
    assert.equal(review.alignment,'sameCategory');
    assert.equal(review.comparison.changes.length,1);
    assert.equal(review.comparison.permissionChanges.length,2);
    console.log(git('--version').toString().trim(), '· linked checkout comparison passed with synthetic CLI evidence.');
  },{ AGENTBASE_BIN: binary });
});
