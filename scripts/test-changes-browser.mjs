import assert from 'node:assert/strict';
import { join } from 'node:path';
import { readFile } from 'node:fs/promises';
import { put } from './lib/fixtures.mjs';
import { projectBrowser } from './lib/project-browser.mjs';

if (process.platform === 'linux') await projectBrowser(async ({
  page, project, goto, main, dialog, btn, act, show, capture, mobile, width,
}) => {
  const endpoint = '**/api/agentbase/projects/*/changes';
  await page.route(endpoint, route => route.fulfill({ status: 503, json: {} }));
  await goto('settings&runtime=changes');
  await show('Change sets unavailable.');
  await page.unroute(endpoint);
  let release;
  const pending = new Promise(resolve => { release = resolve; });
  await page.route(endpoint, async route => { await pending; await route.continue(); });
  await btn('Retry changes').click();
  await show('Reading change sets…');
  release();
  await show('No change sets yet.');
  await page.unroute(endpoint);
  await show('No supported settings available in this file.');
  const shared = join(project, '.claude/settings.json');
  const local = join(project, '.claude/settings.local.json');
  const codex = join(project, '.codex/config.toml');
  const originals = ['{"other":"PRIVATE","spinnerTipsEnabled":true}', '{"showTurnDuration":true}', "web_search='live'\n"];
  const paths = [shared, local, codex];
  const contents = () => Promise.all(paths.map(p => readFile(p, 'utf8')));
  await Promise.all(paths.map((p, i) => put(p, originals[i])));
  await btn('Re-scan').click();
  await main.getByLabel('shared spinnerTipsEnabled').selectOption('unset');
  await main.getByLabel('local showTurnDuration').selectOption('false');
  await main.getByLabel('codex Web search').selectOption('cached');
  for (const name of ['Change sets', 'Change set recovery']) {
    const heading = main.getByRole('heading', { name, exact: true });
    assert.equal(await heading.evaluate(el => getComputedStyle(el).color),
      await main.getByRole('heading', { level: 1 }).first().evaluate(el => getComputedStyle(el).color));
  }
  await capture('changes');
  await btn('Preview change set').click();
  await dialog.getByText('live → cached').waitFor();
  await dialog.getByText('true → Unset').waitFor();
  assert.deepEqual(await contents(), originals);
  await act('Cancel');
  await btn('Preview change set').click();
  await dialog.getByText('live → cached').waitFor();
  await put(shared, originals[0] + ' ');
  await act('Apply change set');
  await dialog.getByText(/fresh preview/).waitFor();
  await act('Review again');
  await act('Apply change set');
  await show('Change set result');
  await show('Changed · Matches written revision');
  assert.deepEqual(await contents(), ['{"other":"PRIVATE"} ', '{"showTurnDuration":false}', 'web_search="cached"\n']);
  const extra = '{"showTurnDuration":false, "other":"KEEP"}';
  await put(local, extra);
  await put(codex, 'web_search="disabled"\n');
  await btn('Re-scan').click();
  await main.locator('#change-set-history summary').first().click();
  await show('Changed · Different revision now');
  await mobile();
  await btn('Preview recovery').click();
  await dialog.getByText('Selective undo').waitFor();
  await dialog.getByText(/Same field changed/).waitFor();
  await capture('changes-recovery');
  await act('Recover listed files');
  await dialog.waitFor({ state: 'detached' });
  await show(/Undo of/);
  assert.deepEqual(await contents(), [originals[0] + ' ', extra.replace('false', 'true'), 'web_search="disabled"\n']);
  assert.ok(!(await main.innerText()).includes('PRIVATE'));
  const rows = main.locator('#change-set-history summary');
  await rows.nth(1).waitFor();
  await btn('Delete set').first().click();
  await act('Delete set permanently');
  await rows.nth(1).waitFor({ state: 'detached' });
  await width();
});
console.log('Change set browser passed for stale review, recovery with unrelated edits, skipped conflicts and deletion.');
