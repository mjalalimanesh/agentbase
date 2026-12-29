import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { isolatedHome, put, bundle } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { connect } from './lib/activity.mjs';
import { binary } from './lib/worker.mjs';

const run = (thread, failed) => [
  { type: 'thread.started', thread_id: thread },
  { type: 'turn.started' },
  { type: 'item.started', item: { id: 'PRIVATE_CALL', type: 'command_execution', command: 'npm test PRIVATE' } },
  { type: 'item.completed', item: { id: 'PRIVATE_CALL', type: 'command_execution', status: failed ? 'denied' : 'completed',
    aggregated_output: 'PRIVATE_OUTPUT', exit_code: failed ? 1 : 0 } },
  { type: failed ? 'turn.failed' : 'turn.completed' },
].map(r => JSON.stringify(r) + '\n');

const browser = await chromium.launch();
try {
  if (process.platform !== 'win32') await isolatedHome(async fixture => {
    await withCli(fixture, async ({ request, base }) => {
      const [{ id }] = (await request('/api/projects')).projects;
      const root = '/api/agentbase/projects/' + id;
      const metadata = () => request(root + '/activity');
      const snapshot = () => request(root + '/history', { method: 'POST', body: { capture: true } });
      const project = fixture.project;
      await request(root + '/activity/consent', { method: 'POST', body: { enabled: true, confirm: true } });
      const config = join(project, '.codex/config.toml');
      await put(config, 'sandbox_mode="workspace-write"');
      await bundle(join(project, '.agents/skills/PRIVATE'), 'PRIVATE_FIRST');
      await snapshot();
      await connect(fixture, 'codex').end(run('PRIVATE_GOOD', false));
      const good = (await metadata()).sessions[0].session.id;
      await put(config, 'sandbox_mode="read-only"');
      await bundle(join(project, '.agents/skills/PRIVATE'), 'PRIVATE_NEXT');
      await snapshot();
      await connect(fixture, 'codex').end(run('PRIVATE_FAIL', true));
      const { entries, sessions } = await metadata();
      const failure = sessions.find(s => s.status === 'failed').session.id;
      const event = entries.find(e => e.event.outcome === 'denied').event.evidence;
      const page = await browser.newPage({ baseURL: base, viewport: { width: 1330, height: 920 } });
      page.setDefaultTimeout(8000);
      const errors = [];
      page.on('pageerror', err => errors.push(err.name));
      await page.route('**/*', route => new URL(route.request().url()).origin === base ? route.continue() : route.abort());
      const main = page.getByRole('main');
      const show = text => main.getByText(text).first().waitFor();
      const capture = async name => {
        assert.ok(!(await main.innerText()).includes('PRIVATE'));
        assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
        if (process.env.AGENTBASE_SCREENSHOTS) await page.screenshot({ path: join(process.env.AGENTBASE_SCREENSHOTS, name + '.png'), animations: 'disabled' });
      };
      const start = performance.now();
      await page.goto('/');
      await main.getByRole('link', { name: /Codex.*failed/i }).first().click();
      await main.getByRole('link', { name: 'What changed?' }).click();
      await show('The runtime reported a denial');
      const found = performance.now();
      await main.getByLabel('Successful baseline').selectOption(good);
      await show('workspace-write → read-only');
      await show('Content changed');
      await show('The selected tools share a command category.');
      const compared = performance.now();
      await capture('investigation');
      await page.setViewportSize({ width: 390, height: 844 });
      await capture('investigation-mobile');
      await main.locator('summary').filter({ hasText: 'Review redacted summary' }).click();
      const downloading = page.waitForEvent('download');
      await main.getByRole('button', { name: 'Download summary' }).click();
      const download = await downloading;
      const text = await readFile(await download.path(), 'utf8');
      assert.match(text, /Snapshot comparison \[snapshots #1 and #2\]/);
      assert.match(text, /sandbox_mode = workspace-write → sandbox_mode = read-only/);
      assert.ok(!text.includes('PRIVATE') && !text.includes(fixture.home) && !text.includes('npm'));
      assert.ok(text.includes(event.slice(0, 16)) && text.includes(failure.slice(0, 16)));
      assert.equal(text, await main.locator('pre').textContent());
      await main.getByRole('link', { name: /Event #4/ }).first().click();
      await show('Investigate this step');
      assert.ok(page.url().includes('event=' + event));
      await main.getByRole('link', { name: 'Investigate this step' }).click();
      await show('The runtime reported a denial');
      await main.getByLabel('Successful baseline').selectOption(good);
      await show('workspace-write → read-only');
      await main.getByRole('link', { name: 'Open History' }).click();
      await show(/2 saved/);
      assert.equal(await main.getByLabel('Baseline').inputValue(), '1');
      assert.equal(await main.getByLabel('Compare with').inputValue(), '2');
      await page.goBack();
      await show('workspace-write → read-only');
      await request(root + '/history', { method: 'DELETE', body: { confirm: true, through: 1 } });
      await show(/Comparison unavailable/);
      assert.equal(await main.getByText('workspace-write → read-only').count(), 0);
      const network = '**/api/agentbase/projects/*/activity/investigate';
      await page.route(network, route => route.fulfill({ status: 503, json: { error: 'Temporarily unavailable' } }));
      await page.reload();
      await show(/Could not reconstruct/);
      await page.unroute(network);
      await main.getByRole('button', { name: 'Retry investigation' }).click();
      await show(/Comparison unavailable/);
      await request(root + '/activity', { method: 'DELETE', body: { confirm: true, through: entries[0].id } });
      await show(/Could not reconstruct/);
      assert.equal(await main.getByText(/Review redacted summary/).count(), 0);
      assert.deepEqual(errors, []);
      console.log('Scripted investigation in Chromium, milliseconds to find failure and compare', Math.round(found - start), Math.round(compared - start));
      await page.close();
    }, { AGENTBASE_BIN: binary });
  });
} finally { await browser.close(); }
