import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { projectBrowser } from './lib/project-browser.mjs';

if (process.platform !== 'win32') await projectBrowser(async ({ page, id, request, goto, btn, act, show }) => {
  let bootstraps = 0;
  const endpoints = [];
  let ready = false;
  page.on('request', req => endpoints.push(new URL(req.url()).searchParams.has('token')));
  page.on('websocket', socket => {
    const url = new URL(socket.url());
    endpoints.push(url.pathname !== '/ws' || !!url.search);
    socket.on('framereceived', frame => {
      if (JSON.parse(frame.payload.toString()).type === 'connected') ready = true;
    });
  });

  const auth = '**/api/auth/token';
  let readyToFail;
  const waiting = new Promise(resolve => { readyToFail = resolve; });
  await page.route(auth, async route => {
    await waiting;
    await route.fulfill({ status: 403, json: { error: 'Private refusal' } });
  });
  await goto('activity');
  await show(/Connecting to AgentBase/);
  readyToFail();
  await show(/Couldn’t connect to AgentBase/);
  assert.equal(ready, false);
  assert.equal(await page.getByText('Private refusal').count(), 0);
  await page.unroute(auth);

  // Give the app a stale credential, then let the real same-origin refresh
  // recover. Intercept no other reads or WebSocket frames.
  await page.route('**/api/auth/token', route => {
    if (++bootstraps === 1) return route.fulfill({ json: { token: '0'.repeat(64) } });
    return route.continue();
  });
  await btn('Try again').click();
  await btn('Enable collection').waitFor();
  for (let i = 0; i < 80 && !ready; i++) await delay(100);
  assert.ok(ready && bootstraps === 2);
  assert.ok(endpoints.length && endpoints.every(value => !value));
  const current = () => request('/api/agentbase/projects/' + id + '/activity');
  const enable = async () => {
    await btn('Enable collection').click();
    await act('Allow metadata');
  };
  let attempts = 0;
  const path = '**/api/agentbase/projects/*/activity/consent';
  await page.route(path, route => {
    attempts++;
    return route.fulfill({ status: 401, json: { error: 'Downstream refusal' } });
  });
  await enable();
  await show('Downstream refusal');
  assert.equal(attempts, 1);
  assert.equal(bootstraps, 2);
  assert.equal((await current()).consent.enabled, false);
  await page.unroute(path);
  await enable();
  await btn('Stop collection').waitFor();
  assert.equal((await current()).consent.enabled, true);
  console.log('Browser session renewal, credential-free URLs and prevention of downstream write retries passed.');
});
