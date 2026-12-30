import { createInterface } from 'node:readline';
import { withPilot } from './pilot/environment.mjs';
import { worksheet } from './pilot/worksheet.mjs';

if (process.platform !== 'linux') {
  console.error('The AgentBase pilot currently requires Linux.');
  process.exitCode = 1;
} else {
  let stopped = false;
  let terminal;
  function stop() {
    stopped = true;
    terminal?.close();
  }
  process.on('SIGINT', stop);
  process.on('SIGTERM', stop);
  try {
    await withPilot(async pilot => {
      const url = await worksheet(pilot);
      if (stopped) return;
      console.log('\nAgentBase pilot · disposable home · synthetic evidence only');
      console.log('Open this worksheet in a private browser window\n' + url);
      console.log('Press Enter for fresh activity. Close the browser window and type q to finish.');
      terminal = createInterface({ input: process.stdin, output: process.stdout });
      terminal.on('SIGINT', stop);
      for await (const line of terminal) {
        if (stopped || line.trim().toLowerCase() === 'q') break;
        if (line.trim()) continue;
        try {
          await pilot.refresh();
          console.log('Fresh observations sent. Unfinished sessions go stale in 60 seconds.');
        } catch {
          console.error('Could not send observations. Check collection consent in the sample project.');
        }
      }
    });
    console.log('Pilot closed. Temporary data removed. Any downloads stay on your device.');
  } catch {
    console.error('Pilot stopped unexpectedly. Check the builds and local loopback access. See docs/pilot.md.');
    process.exitCode = 1;
  } finally {
    terminal?.close();
    process.off('SIGINT', stop);
    process.off('SIGTERM', stop);
  }
}
