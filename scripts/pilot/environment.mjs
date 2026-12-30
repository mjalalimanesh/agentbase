import assert from 'node:assert/strict';
import { randomInt } from 'node:crypto';
import { join } from 'node:path';
import { connect, hook } from '../lib/activity.mjs';
import { withCli } from '../lib/cli-fixture.mjs';
import { isolatedHome, put } from '../lib/fixtures.mjs';
import { lines } from '../lib/inbox.mjs';
import { example, traceClient } from '../lib/traces.mjs';
import { binary } from '../lib/worker.mjs';
import { apiRoot, post } from '../lib/worktrees.mjs';

// These records are inputs to the local metadata reader. No agent, shell
// command, imported hook or provider runs during the exercise.
function stream(id, outcome) {
  const call = { id: 'test', type: 'command_execution', command: 'npm test' };
  return lines([
    { type: 'thread.started', thread_id: id },
    { type: 'turn.started' },
    { type: 'item.started', item: call },
    { type: 'item.completed', item: {
      ...call, status: outcome, exit_code: { completed: 0, failed: 7 }[outcome],
    } },
    { type: outcome === 'denied' ? 'turn.failed' : 'turn.completed' },
  ]);
}

async function seedComparison(fixture, request, id, kind) {
  const root = apiRoot(id);
  await request(root + '/activity/consent', post({ enabled: true, confirm: true }));
  for (const changed of [false, true]) {
    const mode = changed && kind === 'policy' ? 'read-only' : 'workspace-write';
    await put(join(fixture.project, '.codex/config.toml'), 'sandbox_mode = "' + mode + '"\n');
    await put(join(fixture.project, '.claude/settings.json'), {
      spinnerTipsEnabled: !(changed && kind === 'control'),
    });
    await request(root + '/history', post({ capture: true }));
    const status = !changed ? 'completed' : kind === 'policy' ? 'denied' : 'failed';
    await connect(fixture, 'codex').end(stream('case-' + status, status));
  }
  const { sessions } = await request(root + '/activity');
  const failure = sessions.find(s => s.failedTools === 1);
  assert.equal(failure?.status, kind === 'policy' ? 'failed' : 'completed');
  assert.ok(sessions.some(s => s.status === 'completed' && !s.failedTools));
  return failure.session.id;
}

async function prepareReview(fixture, request, id) {
  const api = traceClient(request, id);
  const { project } = await api.list();
  const batch = { project, keepDays: 1, reviewSensitive: true, document: example };
  const { review } = await api.preview(batch);
  const trace = await api.store(batch, review);
  const root = apiRoot(id);
  await request(root + '/activity/consent', post({ enabled: true, connections: true, confirm: true }));
  await put(join(fixture.project, 'CLAUDE.md'), 'Synthetic review instructions');
  await request(root + '/history', post({ capture: true }));
  for (const session_id of ['reviewer', 'verifier']) {
    await hook(fixture, 'SessionStart', { session_id });
    await hook(fixture, 'UserPromptSubmit', { session_id });
  }
  await hook(fixture, 'PreToolUse', {
    session_id: 'reviewer', tool_name: 'Read', tool_use_id: 'settings',
    tool_input: { file_path: 'sample/.env' },
  });
  await hook(fixture, 'PostToolUseFailure', {
    session_id: 'reviewer', tool_name: 'Read', tool_use_id: 'settings',
    tool_input: { file_path: 'sample/.env' },
  });
  let check = 0;
  // Inject a new observation only on the facilitator's explicit request.
  // The app will correctly show unknown after a minute of silence.
  async function refresh() {
    await hook(fixture, 'Notification', { session_id: 'reviewer', notification_type: 'permission_prompt' });
    await hook(fixture, 'PreToolUse', {
      session_id: 'verifier', tool_name: 'Bash', tool_use_id: 'check-' + (++check),
      tool_input: { command: 'npm test' },
    });
  }
  await refresh();
  return { trace: trace.id, refresh };
}

export async function withPilot(run, first = randomInt(2) ? 'policy' : 'control') {
  assert.equal(process.platform, 'linux', 'The pilot requires Linux');
  assert.ok(first === 'policy' || first === 'control');
  await isolatedHome(async fixture => {
    const paths = { monitor: fixture.project };
    for (const [kind, name] of [[first, 'Cedar'], [first === 'policy' ? 'control' : 'policy', 'Maple']]) {
      paths[kind] = join(fixture.projects, name);
      await put(join(paths[kind], 'package.json'), {});
    }
    await withCli(fixture, async ({ base, request }) => {
      const { projects } = await request('/api/projects');
      const locate = kind => projects.find(p => p.path === paths[kind]).id;
      const links = { monitor: base + '/' };
      for (const kind of ['policy', 'control']) {
        const id = locate(kind);
        const session = await seedComparison({ ...fixture, project: paths[kind] }, request, id, kind);
        links[kind] = base + '/projects/' + id + '?view=activity&session=' + session;
      }
      const project = locate('monitor');
      const { trace, refresh } = await prepareReview(fixture, request, project);
      links.workflow = base + '/projects/' + project + '?view=traces&trace=' + trace;
      await run({ links, first, refresh, root: fixture.root, base, request, project });
    }, { AGENTBASE_BIN: binary });
  });
}
