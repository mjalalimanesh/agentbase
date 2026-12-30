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

export function connect({ project, env }, runtime, flag = '--metadata-only', ...options) {
  const process = spawn(binary, ['observe', runtime, flag, ...options], {
    cwd: project, env, stdio: ['pipe', 'pipe', 'pipe'], timeout: 20000,
  });
  const result = once(process, 'close');
  let output = '';
  process.stdin.on('error', () => {});
  for (const stream of [process.stderr, process.stdout]) {
    stream.on('data', data => { output += data; });
  }
  function checkExit(exit, status) {
    assert.deepEqual(exit, [status, null], 'Unexpected reader exit');
    assert.ok(!output.includes('PRIVATE-RUNTIME-TEXT'));
    assert.ok(!output.includes(project));
    if (status === 0 || runtime === 'claude-hook') assert.equal(output, '');
  }
  return {
    feed: records => process.stdin.write(records.join('')),
    flush: records => new Promise((resolve, reject) =>
      process.stdin.write(records.join(''), err => err ? reject(err) : resolve())),
    waitForStop: async status => {
      const expiry = delay(5000, null, { ref: false });
      checkExit(await Promise.race([result, expiry]), status);
    },
    end: async (records = [], status = 0) => {
      process.stdin.end(records.join(''));
      checkExit(await result, status);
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

export function hook(fixture, name, extra = {}, status = 0) {
  const payload = {
    hook_event_name: name, session_id: 'PRIVATE-SESSION', cwd: fixture.project,
    transcript_path: 'PRIVATE-RUNTIME-TEXT', prompt: 'PRIVATE-RUNTIME-TEXT',
    last_assistant_message: 'PRIVATE-RUNTIME-TEXT', ...extra,
  };
  return connect(fixture, 'claude-hook').end([JSON.stringify(payload, null, 2)], status);
}

export async function seedDelegation(fixture) {
  await hook(fixture, 'SessionStart');
  await hook(fixture, 'UserPromptSubmit');
  const agent = { agent_id: 'PRIVATE-AGENT', agent_type: 'PRIVATE-AGENT-TYPE' };
  await hook(fixture, 'SubagentStart', agent);
  const call = {
    tool_name: 'Read', tool_input: { file_path: '/PRIVATE/fixture' }, tool_use_id: 'PRIVATE-USE',
  };
  await hook(fixture, 'PreToolUse', { ...agent, ...call });
  await hook(fixture, 'PostToolUseFailure', { ...call, ...agent, duration_ms: 31, error: 'PRIVATE-RUNTIME-TEXT' });
  await hook(fixture, 'SubagentStop', agent);
  await hook(fixture, 'Notification', { notification_type: 'permission_prompt', message: 'PRIVATE-RUNTIME-TEXT' });
}
