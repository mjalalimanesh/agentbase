import { spawnSync } from 'node:child_process';
import { accessSync, constants } from 'node:fs';
import { isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import concurrently from 'concurrently';

// Only the explicit development entry point builds and selects a local worker.
// The standalone HTTP server never discovers executables in inspected projects.
const cwd = fileURLToPath(new URL('../', import.meta.url));
const filename = process.platform === 'win32' ? 'agentbase-backend.exe' : 'agentbase-backend';
if (!process.env.AGENTBASE_BIN) {
  const build = spawnSync('cargo', ['build', '--workspace', '--locked'], { cwd, stdio: 'inherit' });
  if (build.error || build.status !== 0) {
    console.error('AgentBase requires a stable Rust toolchain or an absolute AGENTBASE_BIN path.');
    process.exit(1);
  }
  process.env.AGENTBASE_BIN = resolve(cwd, process.env.CARGO_TARGET_DIR || 'target', 'debug', filename);
}
if (!isAbsolute(process.env.AGENTBASE_BIN)) throw new Error('Set an absolute AGENTBASE_BIN path');
accessSync(process.env.AGENTBASE_BIN, constants.X_OK);
const { result } = concurrently([
  { command: 'npm --prefix packages/frontend run dev', name: 'frontend', prefixColor: 'cyan' },
  { command: 'npm --prefix packages/backend run dev', name: 'backend', prefixColor: 'green' },
], { cwd, killOthers: ['success', 'failure'] });
try { await result; } catch { process.exitCode = 1; }
