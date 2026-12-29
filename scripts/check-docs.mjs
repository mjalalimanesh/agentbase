import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';

for (const file of ['AGENTS.md', 'README.md', ...(await readdir('docs')).filter(f => f.endsWith('.md')).map(f => 'docs/' + f)]) {
  const source = await readFile(file, 'utf8');
  for (const [, path, anchor] of source.matchAll(/\]\(([^\s#):]*)(?:#([^\s)]+))?\)/g)) {
    const target = path ? resolve(dirname(file), path) : file;
    const text = await readFile(target, 'utf8');
    if (!anchor) continue;
    if (/^L\d+$/.test(anchor)) {
      assert.ok(text.split('\n').length >= Number(anchor.slice(1)), file + ' #' + anchor);
    } else if (target.endsWith('.md')) {
      const headings = [...text.matchAll(/^#+ (.+)$/gm)].map(([, h]) =>
        h.toLowerCase().replace(/[^\p{Letter}\p{Number} _-]/gu, '').replaceAll(' ', '-'));
      assert.ok(headings.includes(anchor), file + ' #' + anchor);
    }
  }
  if (file === 'docs/plan.md') {
    const boxes = source.match(/^\s*- \[[ x]\]/gm);
    const ids = [...source.matchAll(/^\s*- \[[ x]\] \*\*([\w. ]+)\*\*/gm)].map(m => m[1]);
    assert.equal(new Set(ids).size, boxes.length, 'Every item needs a unique checklist ID');
  }
}
console.log('Relative documentation links and checklist IDs passed.');
