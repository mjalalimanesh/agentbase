import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';

const browser = await chromium.launch();
try {
  if (process.platform === 'linux') await isolatedHome(async fixture => {
    const user = join(fixture.home, '.codex/config.toml');
    const file = join(fixture.project, '.codex/config.toml');
    const original = 'sandbox_mode = "workspace-write"\r\n[sandbox_workspace_write]\r\nnetwork_access = false # PRIVATE\r\n';
    const defaults = '[sandbox_workspace_write]\nnetwork_access = true\n';
    await put(user, defaults);
    await put(file, original);
    await withCli(fixture, async ({ base, request }) => {
      const [{ id }] = (await request('/api/projects')).projects;
      const page = await browser.newPage({ baseURL: base, viewport: { width: 1360, height: 900 } });
      page.setDefaultTimeout(8000);
      const errors = [];
      page.on('pageerror', e => errors.push(e.name));
      await page.route('**/*', route => new URL(route.request().url()).origin === base ? route.continue() : route.abort());
      const main = page.getByRole('main');
      const btn = name => main.getByRole('button', { name, exact: true });
      const dialog = page.getByRole('dialog');
      const act = name => dialog.getByRole('button', { name, exact: true }).click();
      const show = text => main.getByText(text).first().waitFor();
      const start = performance.now();
      await page.goto('/projects/' + id);
      await btn('Health').click();
      const network = main.getByRole('heading', { name: 'Network', exact: true }).locator('..');
      await network.getByText(/Workspace · disabled/).waitFor();
      await show(/workspace-write \(shared project\)/);
      const found = performance.now();
      await network.getByRole('link', { name: 'View settings' }).last().click();
      const key = main.getByRole('heading', { name: 'Workspace network access' }).locator('../..');
      await key.getByText('User · enabled').waitFor();
      await key.getByText('Shared project · disabled · highest file').waitFor();
      await key.getByText('Conflicting declarations').waitFor();
      await show(/only when Codex trusts/);
      await show('.codex/config.toml');
      const explained = performance.now();
      async function enable() {
        await btn('Edit Workspace network access').click();
        await act('Preview change');
        await dialog.getByText('disabled → enabled').waitFor();
        await dialog.getByText('.codex/config.toml', { exact: true }).waitFor();
        await dialog.getByText(/outbound network/).waitFor();
        assert.equal(await readFile(file, 'utf8'), original);
        await act('Apply change');
        await key.getByText('Shared project · enabled · highest file').waitFor();
        assert.equal(await readFile(file, 'utf8'), original.replace('false', 'true'));
      }
      await enable();
      await btn('Preview restore').click();
      await dialog.getByText('enabled → disabled').waitFor();
      await act('Restore file');
      await key.getByText('Shared project · disabled · highest file').waitFor();
      assert.equal(await readFile(file, 'utf8'), original);
      const recovered = performance.now();
      console.log('Scripted Codex discovery, diagnosis and exact recovery from project open (ms)',
        [found, explained, recovered].map(n => Math.round(n - start)));
      await enable();
      const unrelated = original.replace('PRIVATE', 'PRIVATE_NEW');
      await put(file, unrelated.replace('false', 'true'));
      await btn('Re-scan').click();
      await btn('Preview restore').first().waitFor({ state: 'detached' });
      await page.setViewportSize({ width: 390, height: 844 });
      await btn('Preview selective undo').first().click();
      await dialog.getByText('enabled → disabled').waitFor();
      assert.ok(!(await dialog.innerText()).includes('PRIVATE'));
      assert.ok(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth));
      if (process.env.AGENTBASE_SCREENSHOTS) await page.screenshot({
        path: join(process.env.AGENTBASE_SCREENSHOTS, 'recovery.png'), animations: 'disabled',
      });
      await act('Undo change');
      await key.getByText('Shared project · disabled · highest file').waitFor();
      assert.equal(await readFile(file, 'utf8'), unrelated);
      assert.equal(await readFile(user, 'utf8'), defaults);
      assert.ok(!(await main.innerText()).includes('PRIVATE'));
      await btn('Preview selective undo').first().click();
      await dialog.getByText(/also changed/).last().waitFor();
      await dialog.getByRole('alert').waitFor();
      assert.equal(await dialog.getByRole('button', { name: 'Undo change' }).count(), 0);
      await act('Cancel');
      assert.deepEqual(errors, []);
      await page.close();
    }, { AGENTBASE_BIN: binary });
  });
} finally {
  await browser.close();
}
