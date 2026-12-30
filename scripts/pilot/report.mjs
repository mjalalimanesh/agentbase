import { exercises, order } from './exercises.mjs';

function requireValid(value) {
  if (!value) throw new Error('Invalid or duplicate pilot record');
}

function shape(value, keys) {
  requireValid(value && typeof value === 'object' && !Array.isArray(value));
  requireValid(Object.keys(value).length === keys.length && keys.every(k => Object.hasOwn(value, k)));
}

function count(n) {
  return Number.isSafeInteger(n) && n >= 0 && n <= 1000000;
}

function elapsed(n) {
  return Number.isSafeInteger(n) && n >= 0 && n <= 86400000;
}

function validate(row) {
  requireValid(row?.version === 1);
  if (row.mode === 'followup') {
    const outcomes = ['monitoringOnly', 'setupOnly', 'mixed', 'noReturn', 'unknown'];
    shape(row, ['version', 'mode', 'activated', ...outcomes]);
    requireValid(count(row.activated) && row.activated > 0 && outcomes.every(k => count(row[k])));
    requireValid(outcomes.reduce((n, k) => n + row[k], 0) === row.activated);
    return;
  }
  shape(row, ['version', 'mode', 'sheet', 'tasks']);
  requireValid(['developer', 'team', 'practice'].includes(row.mode));
  requireValid(typeof row.sheet === 'string' && /^[a-f0-9]{32}$/.test(row.sheet));
  requireValid(Array.isArray(row.tasks));
  const expected = order(row.tasks[0]?.kind, row.mode);
  requireValid(expected.length === row.tasks.length);
  for (const [i, result] of row.tasks.entries()) {
    requireValid(result?.kind === expected[i] && Object.hasOwn(exercises, result.kind));
    if (!i && row.mode !== 'team') requireValid(['control', 'policy'].includes(result.kind));
    if (result.skipped === true) {
      shape(result, ['kind', 'skipped']);
      continue;
    }
    shape(result, ['kind', 'foundMs', 'answerMs', 'assisted', 'checks']);
    requireValid(typeof result.assisted === 'boolean' && elapsed(result.answerMs));
    const names = Object.keys(exercises[result.kind].checks);
    shape(result.checks, names);
    requireValid(names.every(k => typeof result.checks[k] === 'boolean'));
    if (result.foundMs !== null) {
      requireValid(names.includes('step') && elapsed(result.foundMs) && result.foundMs <= result.answerMs);
    }
  }
}

function median(values) {
  if (!values.length) return null;
  values.sort((a, b) => a - b);
  const middle = Math.floor(values.length / 2);
  return values.length % 2 ? values[middle] : (values[middle - 1] + values[middle]) / 2;
}

function timing(rows, key) {
  const values = rows.map(r => r[key]).filter(v => v !== null);
  const medianMs = median(values);
  return { n: values.length, medianMs, ...(key === 'foundMs' && {
    under30Seconds: values.filter(t => t < 30000).length,
    medianUnder30Seconds: medianMs === null ? null : medianMs < 30000,
  }) };
}

function results(kind, sheets) {
  const rows = sheets.flatMap(r => r.tasks.filter(t => t.kind === kind));
  const attempted = rows.filter(t => !t.skipped);
  const unassisted = attempted.filter(t => !t.assisted);
  const correct = unassisted.filter(t => Object.values(t.checks).every(Boolean));
  const checks = Object.keys(exercises[kind].checks);
  const counts = checks.map(k => [k, unassisted.filter(t => t.checks[k]).length]);
  const located = unassisted.filter(t => t.checks.step);
  return {
    assigned: rows.length, skipped: rows.length - attempted.length,
    assisted: attempted.length - unassisted.length, unassisted: unassisted.length,
    unassistedChecksPassed: Object.fromEntries(counts), allChecksPassed: correct.length,
    ...(checks.includes('step') && {
      missedSteps: unassisted.length - located.length,
      correctWithoutTime: located.filter(t => t.foundMs === null).length,
      timeToCorrectStep: timing(located, 'foundMs'),
    }),
    timeToFullExplanation: timing(correct, 'answerMs'),
  };
}

export function summarize(records) {
  const sheets = new Set();
  const participants = [];
  let followup = null;
  let practice = 0;
  for (const row of records) {
    validate(row);
    if (row.mode === 'followup') {
      requireValid(!followup);
      followup = { ...row, monitoringOnlyShare: row.monitoringOnly / row.activated };
      continue;
    }
    requireValid(!sheets.has(row.sheet));
    sheets.add(row.sheet);
    if (row.mode === 'practice') practice++;
    else participants.push(row);
  }
  const developers = participants.filter(r => r.mode === 'developer');
  return {
    developers: developers.length,
    policyFirst: developers.filter(r => r.tasks[0].kind === 'policy').length,
    teams: participants.length - developers.length, practiceExcluded: practice,
    tasks: Object.fromEntries(Object.keys(exercises).map(k => [k, results(k, participants)])),
    followup,
  };
}
