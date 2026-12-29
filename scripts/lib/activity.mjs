import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { readFile } from 'node:fs/promises';
import { setTimeout as delay } from 'node:timers/promises';
import { binary } from './worker.mjs';

const fixture = new URL('../../crates/agentbase-backend/tests/fixtures/runtime-events.json', import.meta.url);
const { runs } = JSON.parse(await readFile(fixture, 'utf8'));

export function source(name) {
  const run = runs.find(r => r.case === name);
  assert.ok(run);
  return run.records.map(r => JSON.stringify({ ...r, untrusted: 'PRIVATE-RUNTIME-TEXT' }) + '\n');
}

export function connect({ project, env }, runtime, flag = '--metadata-only') {
  const process = spawn(binary, ['observe', runtime, flag], {
    cwd: project, env, stdio: ['pipe', 'pipe', 'pipe'], timeout: 20000,
  });
  const result = once(process, 'close');
  let output = '';
  process.stdin.on('error', () => {});
  for (const stream of [process.stderr, process.stdout]) {
    stream.on('data', data => { output += data; });
  }
  return {
    feed: records => process.stdin.write(records.join('')),
    end: async (records = [], status = 0) => {
      process.stdin.end(records.join(''));
      assert.deepEqual(await result, [status, null], 'Unexpected reader exit');
      assert.ok(!output.includes('PRIVATE-RUNTIME-TEXT'));
      assert.ok(!output.includes(project));
      if (status === 0) assert.equal(output, '');
    },
  };
}

export async function untilActivity(query, count) {
  for (let i = 0; i < 100; i++) {
    const result = await query();
    if (result.entries.length === count) return result;
    await delay(40);
  }
  assert.fail('Expected ' + count + ' runtime events');
}
