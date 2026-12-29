import assert from 'node:assert/strict';
import { chromium } from 'playwright';
import { isolatedHome, seedResources, seedSkills } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';

const browser = await chromium.launch();
try {
  await isolatedHome(async fixture => {
    await seedSkills(fixture);
    await seedResources(fixture);
    await withCli(fixture, async ({ base, request }) => {
      const page = await browser.newPage({ baseURL: base, viewport: { width: 1360, height: 880 } });
      page.setDefaultTimeout(12000);
      const errors = [];
      page.on('pageerror', e => errors.push(e.name));
      await page.route('**/*', route => new URL(route.request().url()).origin === base
        ? route.continue() : route.abort());
      const main = page.getByRole('main');
      const show = async (path, expected) => {
        await page.goto(path);
        await main.getByText(expected).first().waitFor();
      };
      await show('/', 'AgentBase backend is off');
      await show('/library', 'Path matches');
      await show('/agents', 'DeepSeek Harness');
      await main.getByText(/Installation and session status are unknown/).waitFor();
      await show('/skills', 'shared-global');
      await show('/matrix', 'shared-global');
      await show('/store', 'Fixture');
      await show('/plugins', 'fixture');
      await show('/memories', 'Codex');
      await show('/instructions', 'sample project');
      await main.getByRole('link', { name: /sample project/ }).click();
      await main.getByText(/AGENTS.md/).first().waitFor();
      await show('/mcp', 'fixture');
      const [{ id }] = (await request('/api/projects')).projects;
      await show('/projects/' + id, 'sample project');
      await main.getByRole('button', { name: /Skills/ }).waitFor();
      await page.setViewportSize({ width: 390, height: 844 });
      const checkWidth = async () => assert.ok(await page.evaluate(() =>
        document.documentElement.scrollWidth <= window.innerWidth), 'unexpected horizontal overflow');
      await checkWidth();
      await page.getByRole('button', { name: 'Open navigation' }).click();
      await page.getByRole('dialog').getByRole('link', { name: 'Agents', exact: true }).click();
      await main.getByText('DeepSeek Harness').waitFor();
      await checkWidth();
      let finish;
      const pending = new Promise(resolve => { finish = resolve; });
      await page.route('**/api/agents', async route => {
        await pending;
        await route.fulfill({ json: { agents: [] } });
      });
      await page.reload({ waitUntil: 'domcontentloaded' });
      await main.getByText('Loading agents...').waitFor();
      finish();
      await main.getByText('No integrations to display.').waitFor();
      await page.route('**/api/agents', route => route.fulfill({ status: 503, json: { error: 'Unavailable' } }));
      await page.reload();
      await main.getByRole('alert').waitFor();
      await page.unroute('**/api/agents');
      await main.getByRole('button', { name: 'Try again' }).click();
      await main.getByText('DeepSeek Harness').waitFor();
      assert.deepEqual(errors, []);
      await page.close();
    });
  });
  console.log('Production UI checks passed in Chromium, including narrow navigation and agent query states.');
} finally {
  await browser.close();
}
