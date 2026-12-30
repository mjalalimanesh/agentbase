import { spawnSync } from 'node:child_process';
import { accessSync, constants, statSync } from 'node:fs';
import { isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const checkout = fileURLToPath(new URL('../../', import.meta.url));

// Only source launchers may select the worker produced by this checkout.
// The standalone server still needs an explicit, trusted absolute path.
export function sourceWorker({ build = true, env = process.env, run = spawnSync } = {}) {
  let executable = env.AGENTBASE_BIN;
  if (executable) {
    if (!isAbsolute(executable)) throw new Error('Set an absolute AGENTBASE_BIN path.');
  } else {
    if (build) {
      const result = run('cargo', ['build', '--workspace', '--locked'], { cwd: checkout, stdio: 'inherit' });
      if (result.error || result.status !== 0) {
        throw new Error('AgentBase needs stable Rust with edition 2024 support or an absolute AGENTBASE_BIN path.');
      }
    }
    executable = resolve(checkout, env.CARGO_TARGET_DIR || 'target', 'debug',
      process.platform === 'win32' ? 'agentbase-backend.exe' : 'agentbase-backend');
  }
  try {
    if (!statSync(executable).isFile()) throw new Error();
    accessSync(executable, constants.X_OK);
  } catch {
    throw new Error('AgentBase worker unavailable. Build it with cargo build --workspace --locked or set AGENTBASE_BIN.');
  }
  return executable;
}
