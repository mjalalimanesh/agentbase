import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { chromium } from 'playwright';

if (!process.env.AGENTBASE_SCREENSHOTS) throw new Error('Capture the browser suite first. See docs/verification.md.');
const { stdout } = await promisify(execFile)(process.execPath, ['scripts/walkthrough.mjs'], {
  maxBuffer: 12 * 1024 * 1024,
});
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ offline: true });
  const external = [];
  page.on('request', req => external.push(new URL(req.url()).protocol));
  await page.setContent(stdout);
  assert.equal(await page.locator('section').count(), 12);
  assert.equal(await page.locator('img').count(), 12);
  assert.ok(await page.locator('img').evaluateAll(images =>
    images.every(img => img.complete && img.naturalWidth === Number(img.getAttribute('width')) && img.naturalHeight === Number(img.getAttribute('height')))));
  assert.ok(await page.locator('a').evaluateAll(links => links.every(link =>
    link.hash && document.getElementById(link.hash.slice(1)))));
  for (const width of [1440, 390, 320]) {
    await page.setViewportSize({ width, height: 850 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
    await page.getByRole('link', { name: 'Workflow traces' }).click();
    assert.ok(page.url().endsWith('#trace-map'));
    await page.locator('#trace-map').getByText('Next →').click();
    assert.ok(page.url().endsWith('#trace-upstream'));
    await page.getByText('Back to start ↑').click();
    assert.ok(page.url().endsWith('#top'));
  }
  assert.deepEqual(external, []);
  console.log('Offline walkthrough passed for 12 captures, links and desktop and narrow widths.');
} finally {
  await browser.close();
}
