import concurrently from 'concurrently';
import { checkout as cwd, sourceWorker } from './lib/source-worker.mjs';

process.env.AGENTBASE_BIN = sourceWorker();
process.env.AGENTBASE_DEV_PROXY = '1';
const { result } = concurrently([
  { command: 'npm --prefix packages/frontend run dev', name: 'frontend', prefixColor: 'cyan' },
  { command: 'npm --prefix packages/backend run dev', name: 'backend', prefixColor: 'green' },
], { cwd, killOthers: ['success', 'failure'] });
try { await result; } catch { process.exitCode = 1; }
