import assert from 'node:assert/strict';
import { projectBrowser } from './lib/project-browser.mjs';

// Do not request OS permissions or send notifications on the test machine.
await projectBrowser(async ({ page, main, btn, show, capture, mobile }) => {
  const path = '/api/agentbase/notices';
  const keys = ['a'.repeat(64)];
  let down = false;
  let reads = 0;
  await page.route('**' + path, route => {
    reads++;
    return route.fulfill(down ? { status: 503, json: { error: 'PRIVATE' } } :
      { json: { enabled: true, keys, ignored: 'PRIVATE' } });
  });
  await page.clock.install();
  await page.addInitScript(() => {
    window.control = { prompts: 0, answer: 'denied', permission: 'default', shown: [], hidden: false };
    Object.defineProperty(document, 'hidden', { get: () => window.control.hidden });
    Object.defineProperty(document, 'visibilityState', { get: () => window.control.hidden ? 'hidden' : 'visible' });
    window.Notification = class {
      static get permission() { return window.control.permission; }
      static requestPermission() {
        window.control.prompts++;
        window.control.permission = window.control.answer;
        return Promise.resolve(window.control.permission);
      }
      constructor(title, options) {
        if (window.control.fail) throw new TypeError('notification preview unsupported');
        this.closed = false;
        this.title = title;
        this.options = options;
        window.control.shown.push(this);
      }
      close() { this.closed = true; this.onclose?.(); }
    };
  });
  const read = () => page.evaluate(() => ({
    prompts: window.control.prompts,
    shown: window.control.shown.map(({ title, options, closed }) => ({ title, options, closed })),
  }));
  const change = o => page.evaluate(o => {
    Object.assign(window.control, o);
    document.dispatchEvent(new Event('visibilitychange'));
  }, o);
  const tick = async (expectFetch = true) => {
    const next = expectFetch && page.waitForResponse(r => r.url().endsWith(path));
    const old = reads;
    await page.clock.fastForward(31000);
    if (next) await next;
    await page.waitForTimeout(80);
    assert.equal(reads, old + Number(expectFetch),'Unexpected request while hidden');
  };
  const enable = () => btn('Enable for this tab').click();
  const expand = () => main.locator('summary').filter({ hasText: 'Desktop alerts' }).click();
  await page.goto('/inbox');
  await show('Desktop alerts');
  await expand();
  assert.deepEqual(await read(),{ prompts:0, shown:[] });
  await change({ hidden:true });
  await tick(false);
  await change({ hidden:false });
  await enable();
  await show('Browser permission blocked');
  assert.deepEqual(await read(),{ prompts:1, shown:[] });
  await change({ permission:'default', answer:'granted' });
  await enable();
  await show('On for this tab');
  await capture('desktop-alerts');
  keys.push('b'.repeat(64));
  await tick();
  await change({ hidden:true });
  await tick();
  assert.deepEqual(await read(),{ prompts:2, shown:[] },'No alerts for backlog or foreground evidence');
  keys.push('c'.repeat(64),'d'.repeat(64));
  await tick();
  await page.waitForFunction(() => window.control.shown.length === 1);
  const first = (await read()).shown[0];
  assert.deepEqual(first, { title:'AgentBase',options: { body:'2 items for review in Inbox',tag:'agentbase-inbox',silent:true },closed:false });
  await tick();
  down = true;
  await tick();
  await show("Desktop alerts paused.");
  assert.ok((await read()).shown[0].closed);
  down = false;
  await tick();
  assert.equal((await read()).shown.length,1);
  await change({ hidden:false });
  await page.getByRole('link',{name:'Activity',exact:true}).first().click();
  await show('See a run as it happens');
  await change({ hidden:true });
  keys.push('e'.repeat(64));
  await tick();
  await page.waitForFunction(() => window.control.shown.length === 2);
  await page.evaluate(() => window.control.shown.at(-1).onclick());
  await change({ hidden:false });
  await show('Desktop alerts');
  assert.ok(page.url().endsWith('/inbox'));
  assert.ok((await read()).shown.at(-1).closed);
  await expand();
  await btn('Stop desktop alerts').click();
  await btn('Enable for this tab').waitFor();
  await change({ hidden:true });
  keys.push('f'.repeat(64));
  await tick(false);
  await change({ hidden:false });
  await enable();
  await show('On for this tab');
  await change({ hidden:true, permission:'denied' });
  await show('Browser permission blocked');
  await change({ hidden:false, permission:'granted' });
  await enable();
  await show('On for this tab');
  await change({ hidden:true,fail:true });
  keys.push('1'.repeat(64));
  await tick();
  await change({ hidden:false });
  await show('Browser alerts unavailable');
  await mobile();
  await capture('desktop-unavailable');
  assert.ok(!(await main.innerText()).includes('PRIVATE'));
  assert.equal((await read()).shown.length,2);
  await page.reload();
  await expand();
  await btn('Enable for this tab').waitFor();
  assert.deepEqual(await read(),{ prompts:0, shown:[] });
});
console.log('Opt-in hidden-tab notifications, privacy, baseline, dismissal, reconnect, revocation and reload passed.');
