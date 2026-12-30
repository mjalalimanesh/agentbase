import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';

// Render from verified fixture results. Settings writes use the Linux edit suite.
export async function checkCoverage(rows) {
  const file = new URL('../../docs/integrations.md', import.meta.url);
  const original = await readFile(file, 'utf8');
  const table = [
    '| Integration | Project skill roots | Read | Write | Live MCP | Activity | Trace | Security |',
    '| --- | --- | --- | --- | --- | --- | --- | --- |',
    ...rows.map(r => '| ' + [
      r.name, r.projectRoots.map(root => '`' + root + '`').join(', '),
      r.read.join(', '), r.write.join(', '), r.liveMcp ? 'Ask' : '—',
      r.hookActivity ? 'Pipe, hooks' : r.activity ? 'Pipe' : '—', r.trace ? 'Selected events' : '—', r.security ? 'Yes' : '—',
    ].join(' | ') + ' |'),
  ].join('\n');
  const marker = '<!-- fixture-matrix -->';
  const [before, , after] = original.split(marker);
  assert.ok(before && after, 'missing coverage markers');
  const next = before + marker + '\n\n' + table + '\n\n' + marker + after;
  if (process.argv.includes('--write')) await writeFile(file, next);
  else assert.equal(original, next, 'Run node scripts/test-inventory.mjs --write and review the updated matrix');
}
