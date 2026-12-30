import { randomBytes } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { exercises, order } from './exercises.mjs';

export async function worksheet({ first, links, root }) {
  const modes = Object.fromEntries(['practice', 'developer', 'team'].map(k => [k, order(first, k)]));
  const setup = { links, sheet: randomBytes(16).toString('hex'), exercises, modes };
  const template = await readFile(new URL('./worksheet.html', import.meta.url), 'utf8');
  const document = template.replaceAll('{{nonce}}', randomBytes(24).toString('base64'))
    .replace('{{setup}}', () => JSON.stringify(setup).replaceAll('<', '\\u003c'));
  const file = join(root, 'worksheet.html');
  await writeFile(file, document, { mode: 0o600, flag: 'wx' });
  return pathToFileURL(file).href;
}
