import assert from 'node:assert/strict';
import { worker } from './lib/worker.mjs';
import { checkCoverage } from './lib/coverage.mjs';
import { readFile, realpath } from 'node:fs/promises';
import { join, relative } from 'node:path';
import { bundle, isolatedHome, projectConsumers, put, seedResources, seedSkills } from './lib/fixtures.mjs';

await isolatedHome(async fixture => {
  const { home, projects, project } = fixture;
  const scanner = await import('../packages/backend/dist/services/scanner.js');
  const { scanInstructions } = await import('../packages/backend/dist/services/instruction-scanner.js');
  const { scanMemories } = await import('../packages/backend/dist/services/memory-scanner.js');
  const { detectMcpServers } = await import('../packages/backend/dist/services/mcp-scanner.js');
  const { detectInstalledPlugins } = await import('../packages/backend/dist/services/installed-plugins.js');
  const { listTemplates, createTemplate } = await import('../packages/backend/dist/services/templates.js');
  const { readFrontmatter } = await import('../packages/backend/dist/services/frontmatter.js');
  const { discoverProjects } = await import('../packages/backend/dist/services/projects.js');

  assert.equal((await scanner.scanAllSkills()).length, 0);
  assert.equal((await scanner.detectAgents()).every(a => !a.detected), true);
  await bundle(join(project, '.agents/skills/example'));
  const sharedOnly = await scanner.detectAgents();
  // Legacy "detected" is a path heuristic. Some primary roots are shared.
  const expected = projectConsumers['.agents/skills'].filter(id => !['pi', 'deepseek-harness'].includes(id));
  assert.deepEqual(sharedOnly.filter(a => a.detected).map(a => a.id).sort(), expected.sort());
  for (const row of sharedOnly) {
    assert.equal(row.installed, undefined);
    assert.equal(row.activeSession, undefined);
  }

  await seedSkills(fixture);
  await seedResources(fixture);
  for (const lang of ['js', 'JavaScript', 'javascript']) {
    // A data-only expression must also be rejected by the executable engine.
    const text = `---${lang}\n({description: "unsupported"})\n---\n`;
    assert.throws(() => readFrontmatter(text), /Executable frontmatter/);
    await put(join(project, '.claude/skills/unsupported/SKILL.md'), text);
    await put(join(home, '.skillhub/templates/unsupported.md'), text);
    await put(join(home, '.codex/plugins/cache/openai-curated/fixture/1/skills/unsupported/SKILL.md'), text);
    await assert.rejects(createTemplate({ name: 'test', content: text }), /Executable frontmatter/);
  }
  assert.equal(readFrontmatter('---json\n{"title":"ok"}\n---\n').data.title, 'ok');
  assert.ok(!(await listTemplates()).some(t => t.id === 'unsupported'));

  const skills = await scanner.scanAllSkills();
  assert.equal(skills.some(s => ['unsupported', 'bad', 'missing', 'dangling'].includes(s.name)), false);
  const agents = await scanner.detectAgents();
  assert.equal(agents.length, 18);
  const ids = rows => [...new Set(rows.map(r => r.agentId ?? r.toolId))].sort();
  assert.deepEqual(ids(skills), agents.map(a => a.id).sort());
  for (const [dir, consumers] of Object.entries(projectConsumers)) {
    assert.deepEqual(ids(skills.filter(s => s.path === join(project, dir, 'example'))), [...consumers].sort(), dir);
  }
  assert.equal(skills.some(s => s.agentId === 'deepseek-harness' && s.name === 'child'), false);
  assert.ok(skills.some(s => s.agentId === 'pi' && s.name === 'child'));
  const paths = new Set();
  for (const s of skills.filter(s => s.scope === 'project')) {
    const key = s.agentId + ':' + await realpath(s.path);
    assert.ok(!paths.has(key), 'one physical skill per consumer: ' + relative(project, s.path));
    paths.add(key);
  }
  const instructions = await scanInstructions([projects]);
  const memories = await scanMemories([projects]);
  assert.deepEqual(ids(instructions),
    ['agents-md', 'claude-code', 'cline', 'copilot', 'cursor', 'deepseek-harness', 'gemini-cli', 'pi', 'windsurf']);
  assert.deepEqual(ids(memories), ['claude-code', 'cline', 'codex', 'gemini-cli', 'windsurf']);
  const mcp = await detectMcpServers([projects]);
  assert.deepEqual(ids(mcp), ['claude-code', 'cline', 'codex', 'continue', 'cursor', 'gemini-cli', 'github-copilot', 'opencode', 'pi', 'windsurf', 'zed']);
  assert.equal(mcp.filter(s => s.scope === 'project').length, 1);
  const plugins = await detectInstalledPlugins();
  assert.deepEqual(ids(plugins), ['claude-code', 'codex', 'cursor', 'gemini-cli', 'opencode']);
  assert.ok(plugins.every(p => p.skillCount === 1 && p.version === '1.0.0'));
  for (const { id } of agents) {
    const source = join(fixture.root, 'source', 'copy-' + id);
    await bundle(source);
    const [result] = await scanner.copySkillToAgents(source, [id], 'copy');
    assert.ok(result.success, id);
    const installed = (await scanner.scanAllSkills(id)).find(s => s.name === 'copy-' + id);
    assert.ok(installed && installed.scope === 'global', id);
    assert.match(await readFile(join(installed.path, 'SKILL.md'), 'utf8'), /Synthetic skill/);
  }
  const coverage = agents.map(({ id, name }) => ({
    id, name,
    projectRoots: Object.keys(projectConsumers).filter(dir => projectConsumers[dir].includes(id))
      .sort((a, b) => Number(a === '.agents/skills') - Number(b === '.agents/skills')),
    read: [
      'Skills',
      ids(instructions).includes(id === 'github-copilot' ? 'copilot' : id) && 'rules',
      ids(memories).includes(id) && 'memory',
      ids(plugins).includes(id) && 'plugins',
      ids(mcp).includes(id) && 'MCP',
      ['deepseek-harness', 'cursor', 'windsurf', 'cline', 'roo'].includes(id) ? 'Settings sources' : 'Settings',
      ['codex', 'claude-code'].includes(id) && 'Hooks',
    ].filter(Boolean),
    write: id === 'claude-code' ? ['Copy', 'Settings (Linux)', 'Hooks (Linux)'] : id === 'codex' ? ['Copy', 'Settings (Linux)'] : ['Copy'], liveMcp: ids(mcp).includes(id),
    activity: ['codex', 'claude-code'].includes(id), hookActivity: id === 'claude-code',
    trace: ['codex', 'claude-code'].includes(id), security: ['codex', 'claude-code'].includes(id),
  }));
  if (process.argv.includes('--rust')) {
    const registry = (await worker(fixture, { version: 1, action: 'registry' })).data;
    assert.deepEqual(registry, coverage);
    await checkCoverage(registry);
    const payload = { version: 1, action: 'project', parent: projects, project, operation: { type: 'inventory' } };
    const { data: { inventory: data } } = await worker(fixture, payload);
    const flags = s => [s.hasScripts, s.hasAssets, s.hasReferences];
    const actual = data.skills.flatMap(s => s.resource.consumers.map(c =>
      [c.runtime, c.path, ...flags(s)]));
    const expected = skills.filter(s => s.scope === 'project').map(s =>
      [s.agentId, relative(project, s.path).split('\\').join('/'), ...flags(s)]);
    assert.deepEqual(actual.sort(), expected.sort());
    assert.equal(data.truncated, false);
    assert.deepEqual(data.gaps.map(g => g.reason).sort(), ['brokenLink', 'invalidMetadata', 'invalidMetadata']);
    assert.ok(Object.values(data.presence).every(p =>
      p.installation === 'unknown' && p.activeSession === 'unknown'));
    assert.equal(data.presence.codex.configuration, 'unknown');
    assert.equal(data.presence.codex.sharedResource, 'observed');
    assert.equal(data.presence.pi.configuration, 'observed');
    const next = await worker(fixture, payload);
    assert.deepEqual(next.data.inventory.skills, data.skills, 'stable IDs and ordering across process restarts');
    assert.ok((await worker(fixture, { ...payload, parent: home })).error);
    assert.ok((await worker(fixture, { ...payload, extra: true })).error);
    console.log(`Rust parity passed for ${actual.length} attributions across ${data.skills.length} physical skills.`);
  } else {
    await checkCoverage(coverage);
  }
  const duplicate = await discoverProjects([projects, projects, join(home, 'missing')]);
  assert.equal(duplicate.length, 2, 'legacy project discovery repeats configured roots');
  assert.equal(duplicate[0].id, duplicate[1].id);
  assert.equal(duplicate[0].path, project);
  console.log('Inventory baseline passed for all 18 agents, 11 MCP sources and 5 plugin caches.');
});
