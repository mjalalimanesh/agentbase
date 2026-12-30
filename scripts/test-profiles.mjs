import assert from 'node:assert/strict';
import { access, readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { binary } from './lib/worker.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { changes, manifest, profileApi, profileItem, seedProfile } from './lib/profile.mjs';

const claude = 'claude-code';
const targets = [claude, 'codex'];
const db = home => join(home, '.skillhub/agentbase/profiles.sqlite3');
const hidden = (data, ...values) => {
  const text = JSON.stringify(data);
  for (const value of ['PRIVATE', ...values]) assert.ok(!text.includes(value), 'private data escaped');
};

async function create() {
  let exported;
  await isolatedHome(async fixture => {
    await seedProfile(fixture);
    await withCli(fixture, async ({ request }) => {
      const [{ id }] = (await request('/api/projects')).projects;
      const api = profileApi(request, id);
      for (const [method, suffix] of [['GET', ''], ['POST', '/query'], ['POST', '/write']]) {
        await request(api.root + suffix, { auth: false, status: 401, method });
      }
      const { profiles, catalog } = await api.index();
      assert.deepEqual(profiles, []);
      const { candidates } = catalog;
      hidden(candidates, fixture.home, fixture.project);
      const items = [...changes];
      for (const family of ['skill', 'hook', 'mcp', 'plugin', 'instruction']) {
        const entries = candidates.filter(c => c.family === family);
        assert.ok(entries.length > 0, 'missing ' + family);
        if (family === 'mcp') assert.equal(entries.length, 1, 'unsafe MCP binding excluded');
        const { revision, executable } = entries[0];
        assert.equal(executable, family !== 'instruction');
        const agents = family === 'instruction' ? targets : targets.filter(t => entries[0].agents.includes(t));
        items.push(profileItem(family, { kind: 'resource', family, revision, agents }, family === 'plugin' ? ['hook'] : []));
      }
      const draft = { base: null, document: JSON.stringify(manifest(items)) };
      for (const invalid of [{ history: [] }, { token: 'PRIVATE' }, { name: '../etc' }, { schema: 2 }]) {
        await api.review({ ...draft, document: JSON.stringify({ ...manifest(items), ...invalid }) }, 422);
      }
      const review = await api.review(draft);
      hidden(review, ...candidates.flatMap(c => [c.reference, c.path]), fixture.home, fixture.project, 'bundle', 'check.sh');
      assert.equal(review.differences.length, items.length);
      const save = { action: 'save', draft, token: review.token };
      await api.write(save, 400, false);
      await assert.rejects(access(db(fixture.home)), { code: 'ENOENT' });
      const result = await api.write(save);
      assert.equal((await stat(db(fixture.home))).mode & 0o777, 0o600);
      const { document } = await api.show(result.version);
      assert.equal(document, review.document);
      exported = { document, ...result.version };
    }, { AGENTBASE_BIN: binary });
  });
  return exported;
}

async function importAndSync(exported) {
  await isolatedHome(async fixture => {
    const { files, originals, shared, local, codex, script } = await seedProfile(fixture, 'alternate');
    await put(join(fixture.projects, 'empty', 'package.json'), {});
    const contents = () => Promise.all(files.map(path => readFile(path, 'utf8')));
    await withCli(fixture, async ({ request }) => {
      const { projects } = await request('/api/projects');
      const api = profileApi(request, projects.find(p => p.path === fixture.project).id);
      const other = profileApi(request, projects.find(p => p.path !== fixture.project).id);
      const { candidates } = (await api.index()).catalog;
      const version = await api.save(exported.document);
      const { profile } = version;
      assert.notEqual(profile, exported.profile);
      assert.equal(version.revision, exported.revision);
      const original = await api.show(version);
      assert.equal(original.document, exported.document);
      assert.equal(original.assignment, null);
      const selection = { version, targets, choices: [] };
      const { rows, token, blocked } = await api.preview(selection);
      assert.ok(blocked > 0);
      assert.deepEqual(rows.filter(r => r.slot === 'instruction').map(r => r.state), ['matched', 'matched']);
      assert.ok(rows.some(r => r.state === 'remove'));
      assert.ok(rows.some(r => r.state === 'add'));
      assert.ok(rows.some(r => r.state === 'change'));
      assert.ok(rows.some(r => r.slot === 'skill' && r.consumers.length > 1));
      assert.ok(rows.some(r => r.slot === 'plugin' && r.dependencies.includes('hook')));
      await api.assign(selection, token, true, 422);
      await api.preview({ ...selection, targets: ['codex', 'codex'] }, 422);
      const unsupported = await other.preview({ ...selection, targets: ['pi'] });
      assert.ok(unsupported.rows.some(r => r.notes.includes('unsupportedAgent')));
      assert.ok((await other.preview(selection)).rows.some(r => r.notes.includes('missingBinding')));
      for (const { slot, target, reference, blocked } of rows) {
        if (!blocked) continue;
        const candidate = candidates.find(c => c.reference === reference);
        const decision = candidate ? { mode: 'map', reference, revision: candidate.revision } :
          slot === 'duration' ? { mode: 'override', spec: { ...changes[2].spec, desired: 'off' } } : { mode: 'replace' };
        selection.choices.push({ slot, target, decision });
      }
      await api.assign(selection, token, true, 409);
      const exceptions = { ...selection, choices: selection.choices.map(c =>
        c.slot === 'search' || c.slot === 'tips' ? { ...c, decision: { mode: c.slot === 'search' ? 'keep' : 'skip' } } : c) };
      const except = await api.preview(exceptions);
      assert.ok(except.rows.some(r => r.state === 'kept'));
      assert.ok(except.rows.some(r => r.state === 'skipped'));
      const baseline = await api.assign(exceptions, except.token, false);
      assert.equal(baseline.files, null);
      assert.equal((await other.show(version)).assignment, null);
      await other.write({ action: 'delete', version }, 409);
      let plan = await api.preview(selection);
      assert.equal(plan.blocked, 0);
      assert.ok(plan.rows.some(r => r.notes.includes('override')));
      assert.equal(plan.changes.files.length, 3);
      assert.deepEqual(await contents(), originals);
      await api.write({ action: 'assign', selection, token: plan.token, apply: true }, 400, false);
      await put(shared, originals[0] + ' ');
      await api.assign(selection, plan.token, true, 409);
      await put(shared, originals[0]);
      const applied = await api.assign(selection, plan.token, true);
      assert.equal(applied.files.outcome, 'applied');
      assert.equal(JSON.parse(await readFile(shared, 'utf8')).disableAllHooks, true);
      assert.equal(JSON.parse(await readFile(local, 'utf8')).showTurnDuration, false);
      assert.match(await readFile(codex, 'utf8'), /hooks\s*=\s*false/);
      plan = await api.preview(selection);
      assert.equal(plan.assigned, true);
      const enable = await api.preview({ ...selection, choices: selection.choices.map(c => c.slot === 'switch'
        ? { ...c, decision: { mode: 'override', spec: { kind: 'hooks', enabled: true } } } : c) });
      assert.equal(enable.rows.filter(r => r.notes.includes('accessExpansion')).length, 2);
      assert.ok(enable.changes.enabling.some(s => s.hooks.length > 0));
      assert.equal(plan.changes, null);
      assert.equal(plan.blocked, 0);
      assert.deepEqual(await api.assign(selection, plan.token, true), { ...applied, files: null });
      assert.equal((await api.show(version)).runs.length, 2);
      const priorScript = await readFile(script, 'utf8');
      await put(script, 'echo changed');
      const drift = await api.preview(selection);
      assert.ok(drift.rows.some(r => r.notes.includes('mappingChanged')));
      assert.ok(drift.rows.some(r => r.dependencies.includes('hook')));
      await api.assign(selection, drift.token, true, 422);
      const check = { action: 'check', selection, token: drift.token };
      const recorded = await api.write(check);
      assert.ok(recorded.blocked >= 2);
      assert.ok(recorded.differences >= recorded.blocked);
      assert.equal(recorded.action, 'checked');
      await put(script, priorScript);
      await api.write(check, 409);
      const next = await api.save(JSON.stringify(manifest(changes, 'Updated settings')), version);
      const diff = await api.show(next, version.revision);
      assert.equal(diff.history.length, 2);
      assert.equal(diff.comparison.length, 5);
      assert.equal(diff.assignment.selection.version.revision, version.revision);
      assert.ok((await api.preview({ version: next, targets, choices: [] })).rows.some(r => r.blocked));
      const revert = () => api.query({ action: 'revert', profile });
      const undo = (token, status) => api.write({ action: 'undo', profile, token }, status);
      const before = await revert();
      assert.ok(before.changes.enabling.some(s => s.hooks.some(h => h.script?.path === 'scripts/check.sh')));
      await put(script, 'echo changed');
      await undo(before.token, 409);
      await put(script, priorScript);
      await put(codex, await readFile(codex, 'utf8') + '# Keep this edit\n');
      await undo(before.token, 409);
      const recovery = await revert();
      assert.deepEqual(recovery.prior, baseline.assignment.selection);
      const restored = await undo(recovery.token);
      assert.equal(restored.files.outcome, 'applied');
      assert.deepEqual(restored.assignment.selection, baseline.assignment.selection);
      assert.deepEqual(await contents(), [originals[0], originals[1], originals[2] + '# Keep this edit\n']);
      const history = await api.show(version);
      assert.deepEqual(history.runs.map(r => r.action), ['reverted', 'checked', 'applied', 'assigned']);
      hidden([history, plan, applied], fixture.home, fixture.project);
      await api.write({ action: 'detach', profile, stamp: baseline.assignment.stamp }, 409);
      await api.write({ action: 'detach', profile, stamp: history.assignment.stamp });
      assert.deepEqual((await api.show(next)).runs, []);
      await api.write({ action: 'delete', version }, 409);
      await api.write({ action: 'delete', version: next });
      assert.deepEqual((await api.index()).profiles, []);
      await assert.rejects(access(join(fixture.project, 'must-not-run')), { code: 'ENOENT' });
    }, { AGENTBASE_BIN: binary });
  });
}

if (process.platform === 'linux') {
  await importAndSync(await create());
  console.log('Profiles passed across two homes, two projects, two runtimes and three files, including stale review and rollback.');
}
