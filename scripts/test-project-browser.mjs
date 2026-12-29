import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { bundle, isolatedHome, put, seedSkills } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';

const browser = await chromium.launch();
try {
  await isolatedHome(async fixture => {
    await withCli(fixture, async ({ base, request }) => {
      const [{ id }] = (await request('/api/projects')).projects;
      const page = await browser.newPage({ baseURL: base, viewport: { width: 1360, height: 900 } });
      page.setDefaultTimeout(8000);
      const errors = [];
      page.on('pageerror', e => errors.push(e.name));
      await page.route('**/*', route => new URL(route.request().url()).origin === base
        ? route.continue() : route.abort());
      const main = page.getByRole('main');
      const btn = name => main.getByRole('button', { name, exact: true });
      const show = text => main.getByText(text).first().waitFor();
      const width = async () => assert.ok(await page.evaluate(() =>
        document.documentElement.scrollWidth <= window.innerWidth), 'unexpected horizontal overflow');
      const screenshot = async name => {
        if (process.env.AGENTBASE_SCREENSHOTS) {
          await page.screenshot({ path: join(process.env.AGENTBASE_SCREENSHOTS, name + '.png') });
        }
      };

      const inventory = '**/api/agentbase/projects/*/inventory';
      await page.route(inventory, route => route.fulfill({ status: 503, json: { error: 'Unavailable' } }));
      await page.goto('/projects/' + id);
      await show(/AgentBase inventory unavailable/);
      await show(/No project-scoped skills/);
      await page.unroute(inventory);
      let finish;
      const pending = new Promise(resolve => { finish = resolve; });
      await page.route(inventory, async route => { await pending; await route.continue(); });
      await btn('Retry inventory').click();
      await show(/Checking project sources/);
      finish();
      await btn('Skill sources').click();
      await show('No project skill files found.');
      await show(/Worktree unknown/);
      const health = '**/api/agentbase/projects/*/health';
      await page.route(health, route => route.fulfill({ status: 503, json: { error: 'Unavailable' } }));
      await btn('Health').click();
      await show(/Could not inspect configuration/);
      await page.unroute(health);
      let releaseHealth;
      const pendingHealth = new Promise(resolve => { releaseHealth = resolve; });
      await page.route(health, async route => { await pendingHealth; await route.continue(); });
      await btn('Retry health check').click();
      await show(/Checking local declarations/);
      releaseHealth();
      await show(/No matches in the checked files/);
      await show(/Auth · Unknown/);
      await btn('Skill sources').click();
      await seedSkills(fixture);
      await btn('Re-scan').click();
      await show('2 scan gaps');
      await show(/10 distinct skill files/);
      await main.locator('summary').filter({ hasText: '2 scan gaps' }).click();
      await show('Broken link');
      await show('Invalid or unsupported metadata');
      await main.locator('summary').filter({ hasText: '.agents/skills/example/SKILL.md' }).click();
      await show('Scripts folder');
      await screenshot('sources');
      const search = main.getByLabel('Filter sources');
      await search.fill('No result');
      await show('No matching sources.');
      await search.fill('Codex');
      await show('.agents/skills/example/SKILL.md');
      await page.setViewportSize({ width: 390, height: 844 });
      await width();
      await screenshot('sources-mobile');
      await btn('Settings').click();
      await show('No readable permission rules found.');
      const sharedSettings = join(fixture.project, '.claude/settings.json');
      const localSettings = join(fixture.project, '.claude/settings.local.json');
      await put(join(fixture.home, '.claude/settings.json'), { showTurnDuration: false, permissions: { deny: ['Bash'] } });
      await put(sharedSettings, { showTurnDuration: true, permissions: { allow: ['Bash'] } });
      await put(localSettings, '{broken');
      await btn('Re-scan').click();
      await show('Invalid or unsupported syntax');
      await show('Winning value unknown');
      await put(localSettings, { showTurnDuration: false });
      await btn('Re-scan').click();
      await show(/Project local · false/);
      await show(/User deny takes priority/);
      await width();
      await screenshot('settings-mobile');
      if (process.platform === 'linux') {
        const dialog = page.getByRole('dialog');
        const act = name => dialog.getByRole('button', { name, exact: true }).click();
        await btn('Edit showTurnDuration').click();
        await act('Preview change');
        await dialog.getByText('false → true').waitFor();
        await width();
        await screenshot('preview-mobile');
        const outside = '{"showTurnDuration":false,"another":25}';
        await put(localSettings, outside);
        await act('Apply change');
        await dialog.getByText(/Review a fresh preview/).waitFor();
        assert.equal(await readFile(localSettings, 'utf8'), outside);
        await act('Refresh preview');
        await act('Apply change');
        await show(/Project local · true/);
        assert.equal(await readFile(localSettings, 'utf8'), outside.replace('false', 'true'));
        await btn('Preview restore').click();
        await act('Cancel');
        await btn('Preview restore').click();
        await act('Restore file');
        await show(/Project local · false/);
        assert.equal(await readFile(localSettings, 'utf8'), outside);
        await show(/Restore blocked/);
        await width();
        await btn('Delete copy').first().click();
        await act('Delete permanently');
        await dialog.waitFor({ state: 'detached' });
        await btn('Delete copy').first().waitFor();
        await btn('Delete copy').nth(1).waitFor({ state: 'detached' });
        assert.equal(await btn('Delete copy').count(), 1);
        await width();
      }
      await btn('Hooks').click();
      await show('No readable hook declarations found.');
      await put(join(fixture.project, '.codex/hooks.json'), { hooks: {
        SessionStart: [{ hooks: [{ type: 'command', command: 'sh ./scripts/missing.sh' }] }],
        UnknownEvent: [{ hooks: [{ type: 'command', command: 'sh ./scripts/setup.sh --secret PRIVATE_ARGUMENT' }] }],
      } });
      await btn('Re-scan').click();
      await show('Missing in project');
      await show('Unrecognized syntax');
      assert.ok(!(await main.innerText()).includes('PRIVATE_ARGUMENT'));
      await width();
      if (process.platform === 'linux') await exerciseHooks(fixture, page, main, btn, show, screenshot);
      await btn('Settings').click();
      await btn('Codex').click();
      await show('Codex settings');
      const codex = join(fixture.project, '.codex/config.toml');
      await put(join(fixture.home, '.codex/config.toml'), 'web_search="disabled"');
      const config = '# keep this comment\r\nweb_search = "live"\r\n[other]\r\nprivate="PRIVATE_FIELD"\r\n';
      await put(codex, config);
      await btn('Re-scan').click();
      await show(/Shared project · live/);
      await show('Conflicting declarations');
      await width();
      await screenshot('codex-mobile');
      assert.ok(!(await main.innerText()).includes('PRIVATE_FIELD'));
      if (process.platform === 'linux') {
        const dialog = page.getByRole('dialog');
        const act = name => dialog.getByRole('button', { name, exact: true }).click();
        await btn('Edit Web search').click();
        await dialog.getByLabel(/New value/).selectOption('cached');
        await act('Preview change');
        await dialog.getByText('live → cached').waitFor();
        await act('Apply change');
        await show(/Shared project · cached/);
        await btn('Preview restore').first().click();
        await act('Restore file');
        await show(/Shared project · live/);
        assert.equal(await readFile(codex,'utf8'), config);
      }
      await put(join(fixture.project, '.mcp.json'), { mcpServers: {
        PRIVATE_SERVER: { type: 'http', url: 'http://example.invalid/PRIVATE', headers: { Authorization: 'Bearer PRIVATE_VALUE' } },
      } });
      await btn('Health').click();
      await show(/Unencrypted remote MCP address/);
      await main.getByLabel('Filter by severity').selectOption('high');
      await main.locator('summary').filter({ hasText: 'Possible inline credential' }).first().click();
      await show('Hypothesis.');
      await width();
      await screenshot('health-mobile');
      await main.getByRole('link', { name: '.mcp.json' }).first().click();
      await show('Review credentials');
      assert.ok(page.url().includes('#server-project-'));
      assert.ok(!(await main.innerText()).includes('PRIVATE'));
      assert.ok(!(await main.innerText()).includes('example.invalid'));
      await page.setViewportSize({ width: 1360, height: 900 });
      await main.getByRole('link', { name: 'Compare access' }).click();
      await main.getByText('Configured access').first().scrollIntoViewIfNeeded();
      await width();
      await screenshot('health');
      await page.setViewportSize({ width: 390, height: 844 });
      await btn('History').click();

      if (process.platform !== 'win32') {
        await show(/No snapshots yet/);
        await btn('Save snapshot').click();
        await show('Saved snapshot #1.');
        await btn('Compare').click();
        await show('No changes observed.');
        await bundle(join(fixture.project, '.pi/skills/example'), 'Changed outside the app');
        await put(join(fixture.project, 'scripts/missing.sh'), 'echo PRIVATE');
        await put(localSettings, { showTurnDuration: false, permissions: { allow: ['Read(/fixture-private)'] } });
        await btn('Compare').click();
        await show('Content changed');
        await show('Review possible permission expansion');
        await show('Review executable hook change');
        assert.ok(!(await main.innerText()).includes('PRIVATE'));
        assert.ok(!(await main.innerText()).includes('fixture-private'));
        await show(/Affected agents · codex, opencode, pi/);
        await width();
        await screenshot('history-mobile');
        await page.setViewportSize({ width: 1360, height: 900 });
        await btn('Save snapshot').click();
        await show('Saved snapshot #2.');
        await main.getByLabel('Baseline').selectOption('1');
        await main.getByLabel('Compare with').selectOption('2');
        await btn('Compare').click();
        await show('Content changed');
        await screenshot('history');
        await btn('Delete history').click();
        await page.getByRole('button', { name: 'Cancel' }).click();
        await show(/2 saved/);
        await btn('Delete history').click();
        await page.getByRole('button', { name: 'Delete snapshots' }).click();
        await show(/No snapshots yet/);
        await page.reload();
        await show(/No snapshots yet/);
      } else {
        await show(/Private history is unavailable/);
      }
      assert.deepEqual(errors, []);
      await page.close();
    }, { AGENTBASE_BIN: binary });
  });
  console.log('Project inventory, fallback, gaps, external changes and history browser checks passed.');
} finally {
  await browser.close();
}

async function exerciseHooks(fixture, page, main, btn, show, screenshot) {
  const dialog = page.getByRole('dialog');
  const act = name => dialog.getByRole('button', { name, exact: true }).click();
  const first = join(fixture.project, 'scripts/check.sh');
  const second = join(fixture.project, 'scripts/other.sh');
  await put(first, 'exit 0');
  await put(second, 'exit 1');
  await btn('Add hook').first().click();
  await dialog.getByLabel('Project script').fill('scripts/missing.sh');
  await act('Preview change');
  await dialog.getByText(/Choose a readable/).waitFor();
  await dialog.getByLabel('Project script').fill('scripts/check.sh');
  await act('Preview change');
  await dialog.getByText(/may run automatically/).waitFor();
  await act('Apply change');
  await show('sh · scripts/check.sh');
  await screenshot('hooks-mobile');
  await btn('Change script').click();
  await dialog.getByLabel('Project script').fill('scripts/other.sh');
  await act('Preview change');
  await act('Apply change');
  await show('sh · scripts/other.sh');
  await btn('Remove hook').click();
  await dialog.getByText(/No handler/).waitFor();
  await act('Apply change');
  await btn('Remove hook').waitFor({ state: 'detached' });
  await dialog.waitFor({ state: 'detached' });
  assert.equal(await btn('Remove hook').count(), 0);
  await main.getByRole('link', { name: 'Manage switch and recovery copies' }).click();
  await btn('Preview restore').first().click();
  await act('Restore file');
  await dialog.waitFor({ state: 'detached' });
  await btn('Hooks').click();
  await show('sh · scripts/other.sh');
  assert.ok(!(await main.innerText()).includes('PRIVATE_ARGUMENT'));
}
