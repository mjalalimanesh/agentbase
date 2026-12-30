// Exercise the HTTP bridge without launching a runtime. Hold the first four
// mock children so request bursts and client cancellations are deterministic.
import assert from 'node:assert/strict';
import childProcess from 'node:child_process';
import { EventEmitter } from 'node:events';
import { syncBuiltinESMExports } from 'node:module';
import { join } from 'node:path';
import { PassThrough } from 'node:stream';
import { setTimeout as delay } from 'node:timers/promises';
import { isolatedHome, put } from './lib/fixtures.mjs';

await isolatedHome(async fixture => {
  const { root, home, projects } = fixture;
  const previous = process.env.AGENTBASE_BIN;
  const binary = join(root, 'fixture-worker');
  const trusted = join(home, '.skillhub/trusted-dirs.json');
  await put(trusted, [projects]);
  const original = childProcess.spawn;
  const live = new Set();
  const calls = [];
  const until = async test => {
    for (let i = 0; i < 200; i++) {
      if (test()) return;
      await delay(10);
    }
    assert.fail('Expected worker state');
  };
  function complete(child, result = 0) {
    assert.ok(live.delete(child));
    child.stdout.end(JSON.stringify({ version: 1, data: child.body.action === 'overview'
      ? { observedAt: 1, rows: [null] } : child.body.operation.type }));
    child.emit('close', result);
  }
  try {
    process.env.AGENTBASE_BIN = binary;
    childProcess.spawn = (file, args, options) => {
      assert.equal(file, binary);
      assert.deepEqual(args, []);
      assert.equal(options.shell, false);
      const child = new EventEmitter();
      child.stdin = new PassThrough();
      child.stdout = new PassThrough();
      child.kill = () => { child.stopped = true; };
      child.stdin.on('data', data => {
        child.body = JSON.parse(data);
        calls.push(child.body.operation?.type ?? child.body.view);
      });
      live.add(child);
      return child;
    };
    syncBuiltinESMExports();
    const { discoverProjects } = await import('../packages/backend/dist/services/projects.js');
    const { projectOperation, agentBaseOverview } = await import('../packages/backend/dist/services/agentbase.js');
    const [{ id }] = await discoverProjects([projects]);
    const request = (type, signal) => projectOperation(id, { type }, signal).catch(e => e.status);
    const all = () => Array.from({ length: 4 }, () => request('health'));
    const batch = all();
    await until(() => live.size === 4);
    const pending = [request('inventory'), request('context'), request('history'),
      agentBaseOverview('activity').then(r => r.projects.length, e => e.status)];
    await delay(80);
    assert.equal(live.size,4);
    for (const child of [...live]) complete(child);
    assert.deepEqual(await Promise.all(batch),Array(4).fill('health'));
    await until(() => live.size === 4);
    for (const child of [...live]) complete(child);
    assert.deepEqual(await Promise.all(pending), ['inventory','context','history',1]);

    const occupied = all();
    await until(() => live.size === 4);
    const canceled = new AbortController();
    const write = request('capture', canceled.signal);
    const denied = request('history');
    canceled.abort();
    assert.equal(await write,503);
    await put(trusted, []);
    for (const child of [...live]) complete(child);
    assert.equal(await denied,403);
    assert.equal(calls.filter(type => type === 'history').length,1);
    assert.ok(!calls.includes('capture'));
    assert.deepEqual(await Promise.all(occupied),Array(4).fill('health'));
    await put(trusted,[projects]);

    const stalled = all();
    await until(() => live.size === 4);
    const first = [...live][0];
    const earlier = calls.length;
    first.stdin.emit('error',new Error('PRIVATE'));
    assert.ok(first.stopped);
    const waiting = Array.from({ length: 12 }, () => request('capture'));
    const settled = await Promise.race([request('hooks'), delay(900,'unexpected wait',{ref:false})]);
    assert.equal(settled,503);
    await delay(50);
    assert.equal(calls.length,earlier,'pipe failure released a slot before closing');
    assert.deepEqual(await Promise.all(waiting),Array(12).fill(503));
    for (const child of [...live]) complete(child);
    assert.deepEqual((await Promise.all(stalled)).filter(x => x === 503),[503]);

    const detached = new AbortController();
    const accepted = request('capture',detached.signal);
    await until(() => live.size === 1);
    detached.abort();
    const submitted = [...live][0];
    assert.ok(!submitted.stopped);
    complete(submitted);
    assert.equal(await accepted,'capture');
    assert.equal(calls.filter(type => type === 'capture').length,1);
    assert.equal(live.size,0);
  } finally {
    childProcess.spawn = original;
    syncBuiltinESMExports();
    if (previous === undefined) delete process.env.AGENTBASE_BIN;
    else process.env.AGENTBASE_BIN = previous;
  }
});
console.log('Bounded worker admission, bursts, cancellation, trust revocation, timeouts and recovery passed.');
