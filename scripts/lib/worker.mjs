import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { resolve } from 'node:path';

export const binary = resolve(process.env.CARGO_TARGET_DIR || 'target', 'debug',
  process.platform === 'win32' ? 'agentbase-backend.exe' : 'agentbase-backend');

export async function worker(fixture, request) {
  const child = spawn(binary, [], {
    env: fixture.env, cwd: fixture.root, timeout: 10000, stdio: ['pipe', 'pipe', 'ignore'],
  });
  const finished = once(child, 'close');
  child.stdin.end(JSON.stringify(request));
  const chunks = [];
  for await (const chunk of child.stdout) chunks.push(chunk);
  assert.deepEqual(await finished, [0, null]);
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}
