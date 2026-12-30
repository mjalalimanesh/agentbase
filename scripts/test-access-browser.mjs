import assert from 'node:assert/strict';
import { dirname, join } from 'node:path';
import { readFile } from 'node:fs/promises';
import { projectBrowser } from './lib/project-browser.mjs';
import { put } from './lib/fixtures.mjs';

const peer = fixture => join(dirname(fixture.project), 'comparison');
async function prepare(fixture) {
  await put(join(fixture.project, '.codex/config.toml'), [
    'sandbox_mode = "read-only"', 'approval_policy = "on-request"', 'web_search = "disabled"',
    '[sandbox_workspace_write]', 'network_access = false',
  ].join('\n'));
  await put(join(fixture.project, '.claude/settings.json'), { permissions: { ask: ['Bash(PRIVATE)'] } });
  await put(join(fixture.project, '.mcp.json'), { mcpServers: {} });
  await put(join(peer(fixture), 'package.json'), {});
  await put(join(peer(fixture), '.codex/config.toml'), [
    'sandbox_mode = "workspace-write"', 'approval_policy = "never"', 'web_search = "live"',
    '[sandbox_workspace_write]', 'network_access = true',
    '[mcp_servers.PRIVATE]', 'enabled = false', 'url = "https://example.invalid/PRIVATE"',
    'bearer_token_env_var = "PRIVATE"', 'enabled_tools = ["PRIVATE"]', 'disabled_tools = []',
  ].join('\n'));
  await put(join(peer(fixture), '.claude/settings.json'), { permissions: {
    allow: ['Bash(PRIVATE)'], deny: ['Read(PRIVATE)'],
  } });
  await put(join(peer(fixture), '.claude/settings.local.json'), '{');
}

await projectBrowser(async fixture => {
  const { page, main, btn, show, projects, capture, mobile, goto } = fixture;
  const other = projects.find(p => p.name === 'comparison').id;
  const region = main.getByRole('region', { name: 'Configured access' });
  const row = name => region.getByRole('group', { name, exact: true });
  const filesystem = row('Filesystem');
  const network = row('Network');
  const shell = row('Shell approvals');
  const servers = row('Tools and auth');
  const target = region.getByLabel('Compare with project');
  const current = region.getByLabel('Current runtime');
  const runtime = region.getByLabel('Comparison runtime');
  const endpoint = '**/api/agentbase/projects/' + other + '/health';
  let release;
  const wait = new Promise(resolve => { release = resolve; });
  let reads = 0;
  await page.route(endpoint, async route => { reads++; await wait; await route.continue(); });
  await goto('health');
  await servers.getByText('0 MCP declarations').first().waitFor();
  await btn('Compare projects').click();
  assert.ok(await btn('Compare').isDisabled());
  await target.selectOption(other);
  assert.equal(reads, 0);
  await btn('Compare').click();
  await show('Reading both projects…');
  release();
  await filesystem.getByText(/workspace-write/).waitFor();
  assert.equal(reads, 1);
  for (const group of [filesystem, network, shell, servers]) await group.getByText('Different').waitFor();
  await servers.getByText('1 disabled').waitFor();
  await servers.getByText('Deny · 0 across 1 list').waitFor();
  await servers.getByText(/Environment reference/).waitFor();
  assert.ok(!(await main.innerText()).includes('PRIVATE'));
  await region.evaluate(el => el.scrollIntoView({ block: 'start' }));
  await capture('access-comparison');
  await runtime.selectOption('claude-code');
  assert.equal(await region.getByText('Different', { exact: true }).count(), 0);
  await shell.getByText('1 allow').waitFor();
  await current.selectOption('claude-code');
  await shell.getByText('1 ask').waitFor();
  await shell.getByText('Partial evidence').waitFor();
  assert.equal(await shell.getByText('Different').count(), 0);
  assert.equal(reads, 1);
  await mobile();
  await region.evaluate(el => el.scrollIntoView({ block: 'start' }));
  await capture('access-partial');
  await page.unroute(endpoint);
  await page.route(endpoint, route => route.fulfill({ status: 403, json: { error: 'PRIVATE' } }));
  await btn('Read again').click();
  await show(/Could not compare access/);
  assert.equal(await region.getByText('1 allow').count(), 0);
  assert.ok(!(await main.innerText()).includes('PRIVATE'));
  await page.unroute(endpoint);
  await put(join(peer(fixture), '.claude/settings.local.json'), '{}');
  await btn('Read again').click();
  await shell.getByText('Different').waitFor();
  await servers.getByText('No parsed MCP source').waitFor();
  const href = await shell.getByRole('link').last().getAttribute('href');
  assert.ok(href.includes('/projects/' + other) && href.includes('runtime=claude-code'));
  await servers.getByRole('link').last().click();
  await show('MCP declarations');
  assert.ok(page.url().endsWith('/projects/' + other + '?view=health#mcp-declarations'));
  await btn('Compare projects').click();
  assert.equal(await target.inputValue(), '');
  await btn('This project only').click();
  await region.getByText(/Auth · Unknown/).first().waitFor();
  await assert.rejects(readFile(join(fixture.home, 'calls')), { code: 'ENOENT' });
  console.log('Two-project access review passed for explicit selection, runtime switching, incomplete sources, stale results and scoped links.');
}, { prepare });
