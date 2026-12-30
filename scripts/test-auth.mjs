import assert from 'node:assert/strict';
import { once } from 'node:events';
import { chmod, link, readFile, stat, symlink } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { WebSocket } from 'ws';
import { localCredentials } from '../packages/backend/dist/services/auth.js';
import { localBind } from '../packages/backend/dist/services/local-access.js';
import { withCli } from './lib/cli-fixture.mjs';
import { isolatedHome, put } from './lib/fixtures.mjs';

const original = process.env.HOST;
try {
  process.env.HOST = '0.0.0.0';
  assert.throws(localBind);
  process.env.HOST = '127.0.0.1';
  assert.equal(localBind(), '127.0.0.1');
} finally {
  if (original === undefined) delete process.env.HOST;
  else process.env.HOST = original;
}
if (process.platform !== 'win32') {
  for (const unsafe of ['permissive', 'symlink', 'shared', 'directory', 'invalid', 'parent']) {
    await isolatedHome(async ({ root, home }) => {
      const dir = join(home, '.skillhub');
      const file = join(dir, 'token');
      const other = join(root, 'other/token');
      await put(other, 'b'.repeat(64));
      await chmod(other, 0o600);
      if (unsafe === 'directory') {
        await symlink(join(root, 'other'), dir);
      } else {
        await put(join(dir, 'seed'), '');
        if (unsafe === 'symlink') await symlink(other, file);
        if (unsafe === 'shared') await link(other, file);
        if (['permissive', 'invalid', 'parent'].includes(unsafe)) {
          await put(file, unsafe === 'invalid' ? 'malformed' : 'a'.repeat(64));
          await chmod(file, unsafe === 'permissive' ? 0o644 : 0o600);
        }
        if (unsafe === 'parent') await chmod(dir, 0o777);
      }
      const bytes = await readFile(file);
      const mode = (await stat(file)).mode;
      await assert.rejects(localCredentials(home), /credential/);
      assert.deepEqual(await readFile(file), bytes);
      assert.equal((await stat(file)).mode, mode);
    }, { trusted: false });
  }
}

const markers = { 'sec-fetch-site': 'same-origin', 'x-agentbase-client': 'browser' };
const timeout = () => ({ signal: AbortSignal.timeout(6000) });
await isolatedHome(async fixture => {
  let owner, temporary;
  await withCli(fixture, async ({ request, token, base, output }) => {
    owner = token;
    for (const headers of [
      {}, { 'x-agentbase-client': 'browser' }, { 'sec-fetch-site': 'same-origin' },
      { ...markers, 'sec-fetch-site': 'same-site' }, { ...markers, 'sec-fetch-site': 'cross-site' },
      { ...markers, 'sec-fetch-site': 'none' }, { ...markers, origin: 'null' },
      { ...markers, origin: 'http://localhost:5173' }, { ...markers, origin: 'https://example.invalid' },
    ]) await request('/api/auth/token', { auth: false, headers, status: 403 });
    const res = await fetch(base + '/api/auth/token', { headers: markers });
    assert.equal(res.status, 200);
    assert.equal(res.headers.get('cache-control'), 'no-store');
    assert.equal(res.headers.get('access-control-allow-origin'), null);
    temporary = (await res.json()).token;
    assert.ok(temporary !== owner && /^[a-f0-9]{64}$/.test(temporary));
    await request('/api/projects', { headers: { 'x-skillhub-token': temporary } });
    for (const url of ['/api/projects', '/api/agentbase/activity', '/api/config']) {
      const result = await fetch(base + url + '?test=PRIVATE_QUERY');
      assert.equal(result.status, 401);
      assert.equal(result.headers.get('x-agentbase-auth'), 'required');
      await request(url, { headers: { origin: 'https://example.invalid' }, status: 403 });
    }

    const url = base.replace('http:', 'ws:') + '/ws';
    for (const [address, options] of [
      [url, {}], [url, { origin: 'http://localhost:5173' }], [url, { origin: 'https://example.invalid' }],
      [url, { origin: 'null' }], [url + '/other', { origin: base }],
      [url + '?token=PRIVATE_QUERY', { origin: base }],
    ]) {
      const client = new WebSocket(address, options);
      await once(client, 'error', timeout());
    }
    for (const value of ['invalid', Buffer.from(temporary), null]) {
      const client = new WebSocket(url, { origin: base });
      let received = false;
      client.on('message', () => { received = true; });
      client.on('open', () => { if (value !== null) client.send(value); });
      const [code] = await once(client, 'close', timeout());
      assert.equal(code, value === null ? 1006 : 1008);
      assert.ok(!received);
    }
    const client = new WebSocket(url, { origin: base });
    const events = [];
    client.on('message', data => events.push(JSON.parse(data)));
    await once(client, 'open', timeout());
    await delay(60);
    assert.equal(events.length, 0);
    client.send(temporary);
    await once(client, 'message', timeout());
    assert.equal(events[0].type, 'connected');
    client.send('no client commands');
    const [code] = await once(client, 'close', timeout());
    assert.equal(code, 1008);
    assert.ok(output().includes('Local request'));
    for (const marker of [owner, temporary, 'PRIVATE_QUERY', fixture.home]) assert.ok(!output().includes(marker));
  }, { SKILLHUB_LOG: '1' });
  await withCli(fixture, async ({ request, token }) => {
    assert.ok(token === owner);
    const renewed = await request('/api/auth/token', { auth: false, headers: markers });
    assert.ok(renewed.token !== temporary);
    await request('/api/projects', { headers: { 'x-skillhub-token': temporary }, status: 401 });
    await request('/api/projects', { headers: { 'x-skillhub-token': renewed.token } });
  });
});
console.log('Browser credential rotation, private owner file, loopback access, log redaction and socket authentication passed.');
