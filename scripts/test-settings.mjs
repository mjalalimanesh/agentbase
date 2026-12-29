import assert from 'node:assert/strict';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { worker } from './lib/worker.mjs';

await isolatedHome(async fixture => {
  const { home, projects, project } = fixture;
  const { detectMcpServers } = await import('../packages/backend/dist/services/mcp-scanner.js');
  const shared = join(project, '.claude/settings.json');
  const local = join(project, '.claude/settings.local.json');
  await put(join(home, '.claude/settings.json'), { disableAllHooks: true });
  await put(shared, {
    disableAllHooks: false, showTurnDuration: true,
    permissions: { allow: ['Bash', 'Read(/fixture-private)'] },
    mcpServers: { fixture: { command: 'fixture-never-run' } },
    other: { preserved: true },
  });
  const inspect = async () => (await worker(fixture, {
    version: 1, action: 'project', parent: projects, project, operation: { type: 'settings' },
  })).data;
  const legacy = (await detectMcpServers([projects])).filter(s => s.agentId === 'claude-code');
  const report = await inspect();
  assert.equal(legacy.length, 1);
  assert.equal(legacy[0].sourceFile, join(project, report.sources[1].path));
  assert.equal(legacy[0].scope, report.sources[1].layer);
  assert.equal(report.sources[1].status, 'parsed');
  assert.equal(report.sources[2].status, 'missing');
  assert.equal(report.resolutions[0].winner, 'project');
  assert.equal(report.resolutions[0].conflict, true);
  assert.ok(!JSON.stringify(report).includes('fixture-private'));
  await put(local, '{broken');
  assert.equal((await inspect()).resolutions[0].winner, null);
  await put(local, { disableAllHooks: true });
  assert.equal((await inspect()).resolutions[0].winner, 'local');
  console.log('Claude settings path parity, precedence, missing and invalid files passed.');
});
