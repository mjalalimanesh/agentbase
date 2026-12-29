import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';

const browser = await chromium.launch();
try {
  await isolatedHome(async fixture => {
    await put(join(fixture.project, '.mcp.json'), { mcpServers: {
      remote: { type: 'http', url: 'https://example.invalid/PRIVATE_ENDPOINT', headers: { Authorization: 'PRIVATE_HEADER' } },
      local: { command: 'fixture-never-run', args: ['PRIVATE_ARGUMENT'], env: { FIXTURE: 'PRIVATE_ENV' } },
    } });
    const calls = async () => (await readFile(join(fixture.home, 'calls'), 'utf8').catch(() => '')).trim().split('\n').filter(Boolean);
    await withCli(fixture, async ({ request, base }) => {
      const { servers } = await request('/api/mcp');
      const page = await browser.newPage({ baseURL: base, viewport: { width: 390, height: 844 } });
      page.setDefaultTimeout(6000);
      const errors = [];
      page.on('pageerror', e => errors.push(e.name));
      await page.route('**/*', route => new URL(route.request().url()).origin === base ? route.continue() : route.abort());
      const main = page.getByRole('main');
      const dialog = page.getByRole('dialog');
      const btn = (name, area = main) => area.getByRole('button', { name, exact: true });
      const width = async () => assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
      const capture = async name => {
        await width();
        assert.ok(!(await page.locator('body').innerText()).includes('PRIVATE'));
        if (process.env.AGENTBASE_SCREENSHOTS) await page.screenshot({ animations: 'disabled', path: join(process.env.AGENTBASE_SCREENSHOTS, name + '.png') });
      };
      await page.goto('/mcp');
      await main.getByText('remote', { exact: true }).waitFor();
      await capture('mcp-list');
      await main.getByText('remote', { exact: true }).click();
      await btn('Fetch tools').click();
      await dialog.getByText('Contact this MCP server?').waitFor();
      await capture('mcp-review');
      await btn('Cancel', dialog).click();
      assert.deepEqual(await calls(), []);
      await btn('Authorize').click();
      await btn('Start authorization', dialog).click();
      await main.getByText(/Authorization complete/).waitFor();
      assert.deepEqual(await calls(), ['agentbase-http']);
      await btn('Fetch tools').click();
      await btn('Fetch tools', dialog).click();
      await main.getByText('fixture-tool').waitFor();
      await main.getByText(/Requested by AgentBase/).waitFor();
      await capture('mcp-result');
      assert.deepEqual(await calls(), ['agentbase-http', 'agentbase-http', 'list-tools']);
      await main.locator('summary').filter({ hasText: 'Manage overrides' }).click();
      await btn('Add').click();
      await main.getByPlaceholder('Header name').fill('Authorization');
      await main.getByPlaceholder('Value', { exact: true }).fill('PRIVATE_OVERRIDE');
      await btn('Replace overrides').click();
      await btn('Confirm', dialog).click();
      await main.getByText(/1 saved header/).waitFor();
      await page.reload();
      await main.getByText(/1 saved header/).waitFor();
      assert.ok(!(await page.content()).includes('PRIVATE_OVERRIDE'));
      await main.locator('summary').filter({ hasText: 'Manage overrides' }).click();
      await btn('Clear credentials').click();
      await btn('Confirm', dialog).click();
      await main.getByText(/0 saved headers/).waitFor();
      assert.equal((await calls()).length, 3);
      if (process.platform !== 'win32') {
        await page.goto('/mcp/' + servers.find(s => s.name === 'local').id);
        await btn('Fetch tools').click();
        await dialog.getByText('Run this MCP server?').waitFor();
        await capture('mcp-stdio');
        await btn('Fetch tools', dialog).click();
        await main.getByText('fixture-tool').waitFor();
        assert.deepEqual((await calls()).slice(-2), ['agentbase-stdio', 'list-tools']);
      }
      assert.deepEqual(errors, []);
      await page.close();
    }, { AGENTBASE_MOCK_MCP: '1' });
  });
} finally {
  await browser.close();
}
console.log('MCP review, cancellation, independent authorization and credential privacy browser checks passed.');
