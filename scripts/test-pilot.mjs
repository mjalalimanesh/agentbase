import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { order, exercises } from './pilot/exercises.mjs';
import { summarize } from './pilot/report.mjs';

function sheet(n, mode, ms = 1000) {
  const tasks = order(n % 2 ? 'policy' : 'control', mode).map(kind => {
    const names = Object.keys(exercises[kind].checks);
    return {
      kind, assisted: false, foundMs: names.includes('step') ? ms : null,
      answerMs: ms + 5000, checks: Object.fromEntries(names.map(k => [k, true])),
    };
  });
  return { version: 1, sheet: n.toString(16).padStart(32,'0'), mode, tasks };
}

const practice = sheet(0, 'practice');
const team = sheet(1, 'team');
const first = sheet(2, 'developer', 40000);
const second = sheet(3, 'developer', 20000);
const third = sheet(4, 'developer', 500);
third.tasks[0] = { kind: 'control', skipped: true };
third.tasks[1].checks.step = false;
third.tasks[2].assisted = true;
first.tasks[0].checks.limits = false;
second.tasks[1].foundMs = null;
const followup = {
  version: 1, mode: 'followup', activated: 10,
  monitoringOnly: 3, setupOnly: 1, mixed: 2, noReturn: 3, unknown: 1,
};
const group = [first, second, third, practice, team];
const report = summarize(group);
assert.equal(report.followup, null);
assert.equal(report.practiceExcluded, 1);
assert.equal(report.teams, 1);
assert.equal(report.developers, 3);
assert.equal(report.policyFirst, 1);
assert.equal(report.tasks.workflow.assigned, 1);
assert.equal(report.tasks.monitor.assisted, 1);
assert.equal(report.tasks.monitor.allChecksPassed, 2);
assert.deepEqual(report.tasks.policy.timeToCorrectStep, {
  n: 2, medianMs: 30000, under30Seconds: 1, medianUnder30Seconds: false,
});
assert.equal(report.tasks.policy.missedSteps, 1);
assert.equal(report.tasks.control.skipped, 1);
assert.equal(report.tasks.control.correctWithoutTime, 1);
assert.equal(report.tasks.control.timeToCorrectStep.medianMs, 40000);
assert.equal(report.tasks.control.unassistedChecksPassed.limits, 1);
assert.equal(report.tasks.control.timeToFullExplanation.medianMs, 25000);
assert.equal(summarize([team]).tasks.policy.timeToCorrectStep.medianUnder30Seconds, null);
assert.equal(summarize([followup]).followup.monitoringOnlyShare, 0.3);
assert.throws(() => summarize([followup, followup]));
assert.throws(() => summarize([first, first]));
assert.throws(() => summarize([{ ...followup, unknown: 0 }]));
assert.throws(() => summarize([{ ...followup, activated: 9, unknown: -1 }]));
for (const change of [
  { foundMs: -1 }, { foundMs: 50000 }, { answerMs: 1.2 }, { assisted: 1 }, { kind: 'policy' },
  { checks: { raw: 'PRIVATE' } }, { name: 'PRIVATE' }, { skipped: true }, { kind: 'monitor' },
]) {
  const copy = structuredClone(first);
  Object.assign(copy.tasks[0], change);
  assert.throws(() => summarize([copy]));
}

await isolatedHome(async ({ root, env }) => {
  const file = join(root, 'scores.json');
  const run = () => {
    const result = spawnSync(process.execPath, ['scripts/pilot-report.mjs', file], { env, encoding: 'utf8' });
    assert.ifError(result.error);
    return result;
  };
  await put(file, team);
  const cli = run();
  assert.equal(cli.status, 0);
  assert.deepEqual(JSON.parse(cli.stdout), summarize([team]));
  for (const payload of ['{PRIVATE', { ...team, name: 'PRIVATE' }, 'PRIVATE'.repeat(3000)]) {
    await put(file, payload);
    const failure = run();
    assert.equal(failure.status, 1);
    assert.ok(!failure.stdout && !failure.stderr.includes('PRIVATE') && !failure.stderr.includes(root));
  }
});
console.log('Pilot scores passed for case order, denominators, missed evidence, controls, practice exclusion and private reporting.');
