import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const entrypoint = fileURLToPath(new URL('../../packages/backend/dist/index.js', import.meta.url));
const mocks = new URL('./mock-external.mjs', import.meta.url).href;

export async function withCli({ env, root, home }, run, options = {}, launch = [entrypoint]) {
  const listener = createServer();
  listener.listen(0, '127.0.0.1');
  await once(listener, 'listening');
  const { port } = listener.address();
  await new Promise(resolve => listener.close(resolve));
  const base = 'http://127.0.0.1:' + port;
  // Deliberately exclude parent credentials, real CLI paths and startup output.
  const child = spawn(process.execPath, ['--import', mocks, ...launch], {
    cwd: root, stdio: 'ignore',
    env: {
      ...env, ...options, PATH: root, HOST: '127.0.0.1', PORT: String(port),
      ...(process.platform === 'win32' ? { SystemRoot: process.env.SystemRoot } : {}),
    },
  });
  const exited = once(child, 'exit');
  const pidFile = join(home, '.skillhub/server.pid');
  try {
    for (let i = 0; i < 200; i++) {
      assert.equal(child.exitCode, null, 'CLI exited before startup');
      if (await readFile(pidFile, 'utf8').catch(() => '') === String(child.pid)) break;
      await delay(50);
    }
    assert.equal(await readFile(pidFile, 'utf8'), String(child.pid));
    const token = await readFile(join(home, '.skillhub/token'), 'utf8');
    assert.ok(token.length > 0);
    async function request(path, { method = 'GET', body, status = 200, headers = {}, auth = true } = {}) {
      const response = await fetch(base + path, {
        method, headers: {
          ...(auth ? { 'x-skillhub-token': token } : {}),
          ...(body !== undefined ? { 'content-type': 'application/json' } : {}),
          ...headers,
        },
        body: body !== undefined ? JSON.stringify(body) : undefined,
        signal: AbortSignal.timeout(10000),
      });
      assert.equal(response.status, status, method + ' ' + path);
      return response.json();
    }
    await run({ base, request, token, pidFile });
  } finally {
    if (child.exitCode === null) child.kill('SIGTERM');
    const timer = setTimeout(() => child.kill('SIGKILL'), 5000);
    try { assert.deepEqual(await exited, [0, null]); } finally { clearTimeout(timer); }
  }
  await assert.rejects(readFile(pidFile), { code: 'ENOENT' });
}
