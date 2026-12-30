import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { withCli } from './lib/cli-fixture.mjs';
import { isolatedHome } from './lib/fixtures.mjs';
import { checkout, sourceWorker } from './lib/source-worker.mjs';
import { binary } from './lib/worker.mjs';

const launch = fileURLToPath(new URL('./start.mjs', import.meta.url));
const target = dirname(dirname(binary));
const env = { CARGO_TARGET_DIR: target };
let calls = 0;
function run(command, args, options) {
  assert.equal(command, 'cargo');
  assert.deepEqual(args, ['build', '--workspace', '--locked']);
  assert.equal(options.cwd, checkout);
  calls++;
  return { status: 0 };
}
assert.equal(sourceWorker({ env, run }), binary);
assert.equal(sourceWorker({ env, build: false, run }), binary);
assert.equal(sourceWorker({ env: { AGENTBASE_BIN: binary }, run }), binary);
assert.throws(() => sourceWorker({ env: { AGENTBASE_BIN: 'local' }, run }), /absolute/);
assert.throws(() => sourceWorker({ env: { AGENTBASE_BIN: checkout }, run }), /unavailable/);
assert.throws(() => sourceWorker({ env, run: () => ({ status: 101 }) }), /stable Rust/);
assert.throws(() => sourceWorker({ env, run: () => ({ status: null, error: new Error() }) }), /stable Rust/);
assert.equal(calls, 1);

await isolatedHome(async fixture => {
  assert.throws(() => sourceWorker({ env: { CARGO_TARGET_DIR: resolve(fixture.root, 'absent') }, build: false }), /unavailable/);
  const check = async ({ base, request }) => {
    const response = await fetch(base + '/');
    assert.equal(response.status, 200);
    assert.match(await response.text(), /id="root"/);
    const activity = await request('/api/agentbase/activity');
    assert.equal(activity.enabled, true);
    assert.deepEqual(activity.projects.map(p => p.name), ['sample project']);
  };
  await withCli(fixture, check, env, [launch, '--built']);
  await withCli(fixture, check, { AGENTBASE_BIN: binary }, [launch]);
});
console.log('AgentBase source launchers passed for automatic builds, explicit worker paths, missing builds and production preview.');
