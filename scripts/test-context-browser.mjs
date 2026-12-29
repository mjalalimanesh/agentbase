import assert from 'node:assert/strict';
import { rename } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { binary } from './lib/worker.mjs';
import { withCli } from './lib/cli-fixture.mjs';

const browser = await chromium.launch();
try {
  await isolatedHome(async fixture => {
    await withCli(fixture, async ({ base, request }) => {
      const [{ id }] = (await request('/api/projects')).projects;
      const page = await browser.newPage({ baseURL: base, viewport: { width: 1360, height: 900 } });
      const errors = [];
      page.setDefaultTimeout(7500);
      page.on('pageerror', e => errors.push(e.name));
      await page.route('**/*', route => new URL(route.request().url()).origin === base ? route.continue() : route.abort());
      const main = page.getByRole('main');
      const btn = name => main.getByRole('button', { name, exact: true });
      const show = text => main.getByText(text).first().waitFor();
      const dialog = page.getByRole('dialog');
      const confirm = async name => {
        await dialog.getByRole('button', { name, exact: true }).click();
        await dialog.waitFor({ state: 'detached' });
      };
      const screenshot = async name => {
        if (process.env.AGENTBASE_SCREENSHOTS) await page.screenshot({ path: join(process.env.AGENTBASE_SCREENSHOTS, name + '.png') });
      };
      const width = async () => assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
      const endpoint = '**/api/agentbase/projects/*/context';
      await page.route(endpoint, route => route.fulfill({ status: 503, json: {} }));
      await page.goto('/projects/' + id + '?view=context');
      await show(/Could not inspect project context/);
      await page.unroute(endpoint);
      let release;
      const pending = new Promise(resolve => { release = resolve; });
      await page.route(endpoint, async route => { await pending; await route.continue(); });
      await btn('Retry context scan').click();
      await show(/Checking context and bundle files/);
      release();
      await show('No matching bundles found.');
      await show('No matching documents found.');
      await page.unroute(endpoint);
      const skill = join(fixture.project, '.agents/skills/example');
      await put(join(skill, 'SKILL.md'), '# hi\n');
      await put(join(fixture.project, 'skills-lock.json'), { version: 2, skills: { example: {
        source: 'studio/example', sourceType: 'github',
        computedHash: '93c36952d8843b33e68ae970ebabcc03e1687c9bb0dd1ecaf357060318952f55',
      } } });
      await put(join(fixture.project, 'AGENTS.md'), 'PRIVATE');
      await put(join(fixture.project, 'AGENTS.override.md'), 'PRIVATE');
      await put(join(fixture.home, '.codex/memories/MEMORY.md'), 'PRIVATE');
      await put(join(fixture.project, 'plugins/formatter/plugin.json'), { dependencies: ['examples'] });
      await btn('Re-scan').click();
      await show('First nonempty file');
      await show('Override takes priority');
      await show(/metadata only/);
      await show('Lock matches');
      await screenshot('context');
      await main.getByLabel('Filter context').fill('formatter');
      await main.locator('summary').filter({ hasText: 'plugins/formatter' }).click();
      await show(/No exact version identified/);
      await show(/Origin unknown/);
      await btn('Skill sources').click();
      await main.locator('summary').filter({ hasText: 'example' }).click();
      await main.getByRole('link', { name: /Review bundle origin/ }).click();
      await btn('Review pin').click();
      await confirm('Cancel');
      await btn('Review pin').click();
      await confirm('Save pin');
      await show('Pin matches');
      await put(join(skill, 'companion.txt'), 'PRIVATE');
      await btn('Re-scan').click();
      await show('Pin mismatch');
      await show('Lock mismatch');
      await page.setViewportSize({ width: 390, height: 844 });
      await width();
      await btn('Review new pin').click();
      await dialog.evaluate(el => Promise.all(el.getAnimations().map(a => a.finished)));
      assert.ok(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth));
      await width();
      await screenshot('context-pin');
      await put(join(skill, 'companion.txt'), 'PRIVATE_NEW');
      await confirm('Save pin');
      await show(/reviewed state has changed/);
      await btn('Review new pin').click();
      await confirm('Save pin');
      await show('Pin matches');
      await show('Lock mismatch');
      await main.getByRole('link', { name: 'Show all context' }).click();
      await btn('Review mismatches · 1').click();
      await show('Show all resources');
      await rename(skill, join(fixture.project, 'moved'));
      await btn('Re-scan').click();
      await show(/was absent from this scan/);
      await btn('Remove pin').click();
      await confirm('Remove pin');
      await main.getByText(/was absent from this scan/).waitFor({ state: 'hidden' });
      assert.ok(!(await main.innerText()).includes('PRIVATE'));
      assert.deepEqual(errors, []);
      await page.close();
    }, { AGENTBASE_BIN: binary });
  });
} finally {
  await browser.close();
}
console.log('Context browser passed for discovery, review, changed bytes, stale confirmation and orphan removal.');
