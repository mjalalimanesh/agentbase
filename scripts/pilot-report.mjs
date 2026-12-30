import { open } from 'node:fs/promises';
import { summarize } from './pilot/report.mjs';

const files = process.argv.slice(2);
try {
  if (!files.length) throw new Error();
  const rows = [];
  for (const file of files) {
    const handle = await open(file);
    try {
      const stat = await handle.stat();
      if (!stat.isFile() || stat.size > 16384) throw new Error();
      rows.push(JSON.parse(await handle.readFile('utf8')));
    } finally {
      await handle.close();
    }
  }
  console.log(JSON.stringify(summarize(rows), null, 2));
} catch {
  console.error('Provide one or more valid, distinct pilot worksheets and at most one week-two count file. See docs/pilot.md.');
  process.exitCode = 1;
}
