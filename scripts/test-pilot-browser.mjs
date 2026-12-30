import assert from 'node:assert/strict';
import { access, readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { withPilot } from './pilot/environment.mjs';
import { worksheet } from './pilot/worksheet.mjs';
import { summarize } from './pilot/report.mjs';

if (process.platform === 'linux') {
  const browser = await chromium.launch();
  let root;
  try {
    await withPilot(async pilot => {
      root = pilot.root;
      const url = await worksheet(pilot);
      assert.equal((await stat(new URL(url))).mode & 0o777, 0o600);
      const source = await readFile(new URL(url), 'utf8');
      assert.ok(!/token=|PRIVATE[-_]|x-skillhub-token|agentbase-test-/.test(source));
      const context = await browser.newContext({ viewport: { width: 980, height: 920 } });
      const errors = [];
      context.setDefaultTimeout(7000);
      context.on('page', page => page.on('pageerror', e => errors.push(e.name)));
      await context.route('**/*', route => {
        const href = route.request().url();
        if (href === url || new URL(href).origin === pilot.base || href.startsWith('blob:')) return route.continue();
        errors.push('Nonlocal request');
        return route.abort();
      });
      const page = await context.newPage();
      const btn = name => page.getByRole('button', { name });
      async function capture(name) {
        assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        if (process.env.AGENTBASE_SCREENSHOTS) {
          await page.screenshot({ path: join(process.env.AGENTBASE_SCREENSHOTS, name + '.png'), fullPage: true });
        }
      }
      const open = async kind => {
        assert.ok(await btn('Start timing').isDisabled());
        const tab = context.waitForEvent('page');
        await page.getByRole('link').click();
        const app = await tab;
        await app.waitForURL(pilot.links[kind]);
        const main = app.getByRole('main');
        await main.waitFor();
        assert.ok(!await app.evaluate(() => !!window.opener || !!document.referrer));
        await btn('Start timing').click();
        return { app, main };
      };
      await page.goto(url);
      assert.ok(await btn(/Developer/).isDisabled());
      await capture('pilot-start');
      await page.getByRole('checkbox').check();
      await btn(/Developer/).click();
      for (const kind of ['control', 'policy']) {
        const { app, main } = await open(kind);
        const timeline = main.getByRole('region', { name: 'Timeline' });
        await timeline.getByText(kind === 'policy' ? 'denied' : 'exit 7').first().waitFor();
        await btn('Step identified').click();
        await main.getByRole('link', { name: 'What changed?' }).click();
        await main.getByLabel('Successful baseline').selectOption({ index: 1 });
        await main.getByText(kind === 'policy' ? 'workspace-write → read-only' : /spinnerTipsEnabled/).first().waitFor();
        await btn('Stop and score').click();
        if (kind === 'control') {
          await page.setViewportSize({ width: 360, height: 800 });
          await capture('pilot-key');
        }
        await app.close();
        for (const field of (await page.getByRole('checkbox').all()).slice(0,5)) await field.check();
        await btn('Next task').click();
      }
      await pilot.refresh();
      const { app, main } = await open('monitor');
      await main.getByRole('link', { name: /Claude Code.*waiting/i }).first().waitFor();
      await main.getByRole('link', { name: /Claude Code.*running/i }).first().waitFor();
      await app.close();
      await btn('Stop and score').click();
      await page.getByRole('checkbox').last().check();
      await btn('Review scores').click();
      await page.locator('summary').click();
      await capture('pilot-review');
      const download = page.waitForEvent('download');
      await btn('Download scores').click();
      const contents = await readFile(await (await download).path(), 'utf8');
      assert.equal(contents, await page.locator('pre').textContent());
      assert.ok(!contents.includes(root) && !contents.includes('127.0.0.1') && !contents.includes('session='));
      const scores = summarize([JSON.parse(contents)]);
      assert.equal(scores.tasks.control.timeToCorrectStep.n, 1);
      assert.equal(scores.tasks.policy.allChecksPassed, 1);
      assert.equal(scores.tasks.monitor.assisted, 1);
      await btn('Clear this sheet').click();
      assert.equal(await page.locator('pre').count(), 0);
      await page.reload();
      await page.getByRole('checkbox').check();
      await btn(/Team/).click();
      const team = await open('workflow');
      await team.main.getByRole('region', { name: 'Relationship map' }).waitFor();
      await btn('Interrupted').click();
      await page.getByText(/workflow · skipped/).waitFor();
      assert.deepEqual(errors, []);
      await context.close();
    }, 'control');
  } finally {
    await browser.close();
  }
  await assert.rejects(access(root), { code: 'ENOENT' });
  console.log('Isolated pilot, real investigation links, timing controls, private score export and cleanup passed.');
}
