// Browser workflows against a production build, with only a temporary home,
// a loopback server and the locally compiled AgentBase worker available.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { isolatedHome } from './fixtures.mjs';
import { binary } from './worker.mjs';
import { withCli } from './cli-fixture.mjs';

export async function projectBrowser(run, options = {}) {
  const browser = await chromium.launch();
  try {
    await isolatedHome(async fixture => {
      if (options.prepare) await options.prepare(fixture);
      await withCli(fixture, async ({ request, base }) => {
        const { projects } = await request('/api/projects');
        const { id } = projects.find(p => p.path === fixture.project) ?? projects[0];
        const page = await browser.newPage({ baseURL: base, viewport: { width: 1360, height: 900 }, acceptDownloads: true });
        const errors = [];
        page.setDefaultTimeout(9000);
        page.on('pageerror', e => errors.push(e.name));
        await page.route('**/*', route => new URL(route.request().url()).origin === base ? route.continue() : route.abort());
        const main = page.getByRole('main');
        const dialog = page.getByRole('dialog');
        const btn = name => main.getByRole('button', { name, exact: true });
        const act = name => dialog.getByRole('button', { name, exact: true }).click();
        const show = text => main.getByText(text).first().waitFor();
        const width = async () => {
          assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'horizontal overflow');
          if (await dialog.isVisible()) assert.ok(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth), 'dialog overflow');
        };
        const capture = async name => {
          await width();
          if (process.env.AGENTBASE_SCREENSHOTS) await page.screenshot({
            path: join(process.env.AGENTBASE_SCREENSHOTS, name + '.png'), animations: 'disabled',
          });
        };
        const mobile = () => page.setViewportSize({ width: 390, height: 844 });
        const goto = view => page.goto('/projects/' + id + '?view=' + view);
        await run({ ...fixture, page, base, request, projects, id, main, dialog, btn, act, show, width, capture, mobile, goto });
        assert.deepEqual(errors, []);
        await page.close();
      }, { AGENTBASE_BIN: binary });
    });
  } finally {
    await browser.close();
  }
}
