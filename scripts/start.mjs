import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { checkout, sourceWorker } from './lib/source-worker.mjs';

const frontend = process.env.SKILLHUB_FRONTEND_DIST || join(checkout, 'packages/frontend/dist');
if (!existsSync(join(frontend, 'index.html')) || !existsSync(join(checkout, 'packages/backend/dist/index.js'))) {
  throw new Error('Missing AgentBase application build. Run npm run build first.');
}
process.env.AGENTBASE_BIN = sourceWorker({ build: process.argv[2] !== '--built' });
await import('../packages/backend/dist/index.js');
