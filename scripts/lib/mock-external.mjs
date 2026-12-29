// Loaded only in the isolated CLI under test. Deny external I/O unless mocked.
import childProcess from 'node:child_process';
import { syncBuiltinESMExports } from 'node:module';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';
import { appendFileSync } from 'node:fs';
import { join } from 'node:path';

const record = name => appendFileSync(join(process.env.HOME, 'calls'), name + '\n');
const deny = () => {
  record('unexpected');
  throw new Error('Unexpected external action in CLI test');
};
globalThis.fetch = async url => {
  if (String(url) !== 'https://skills.sh/api/v1/skills/curated') return deny();
  record('curated');
  return Response.json({ skills: [{ name: 'fixture' }] });
};
const realSpawn = childProcess.spawn;
childProcess.spawn = (file, args, options) => {
  if (process.env.AGENTBASE_BIN && file === process.env.AGENTBASE_BIN) return realSpawn(file, args, options);
  if (!args.some(arg => arg === 'find' || arg.includes('"find"'))) return deny();
  record('find');
  const command = new EventEmitter();
  command.stdout = new PassThrough();
  command.stderr = new PassThrough();
  process.nextTick(() => {
    command.stdout.end('sample/repo@fixture 1.2K installs\n└ https://example.invalid/fixture\n');
    command.emit('close', 0);
  });
  return command;
};
for (const name of ['exec', 'execSync', 'execFile', 'execFileSync', 'spawnSync', 'fork']) childProcess[name] = deny;
syncBuiltinESMExports();
