// Build a standalone, offline guide from the synthetic Chromium suite.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';

const source = process.env.AGENTBASE_SCREENSHOTS;
if (!source) throw new Error('Set AGENTBASE_SCREENSHOTS to the verified browser capture directory.');

const chapters = [
  ['Configuration', [
    ['directory-preview', 'Choose which projects to inspect',
      'In Settings, add a parent directory and review the resolved path. Access includes future projects directly inside that directory. Connecting a runtime takes a separate decision.'],
    ['access-comparison', 'Compare two sets of permissions',
      'The first project declares a read-only filesystem. The second allows workspace writes and enables networking. Follow View settings to examine a declaration. Only runtime evidence can show whether an agent used that access.'],
    ['recovery', 'Undo one change',
      'A later edit changed another part of the Codex file. Selective undo offers to disable workspace networking while preserving that edit. The browser check compares the resulting file with the expected bytes.'],
  ]],
  ['Profiles', [
    ['profiles-editor', 'Build a reusable profile',
      'Group selected Claude Code and Codex settings with a hook reference. Review the version before saving it. The profile carries a reference to the script and its expected content digest.'],
    ['profiles-import', 'Review an incoming version',
      'A portable profile can refer to local files. Match them on the destination machine and review the changes there. A reference alone cannot supply or run a missing script.'],
  ]],
  ['Activity', [
    ['overview-running', 'Find a running session',
      'One Claude Code session is still running among 29 recorded sessions. Select Running and open Last action to reach its result. From tool call leads to the earlier evidence for the command category.'],
    ['inbox-home', 'Decide what to investigate',
      'Open a grouped alert to inspect the events behind it. An elevation request does not prove that access was granted. The security checks are experimental and can miss events or flag benign activity.'],
    ['relationships', 'Follow a reported child session',
      'Expand Reported subagents. In this example the child has a failed tool call. The parent can report a successful handoff even when work in the child fails.'],
    ['worktree-report', 'Compare a failure with a successful run',
      'Choose a baseline in a linked Git worktree. The two snapshots belong to separate projects even when both are numbered 1. A difference is a lead to check against the timeline.'],
  ]],
  ['Workflow traces', [
    ['trace-map', 'Follow work across two systems',
      'In a project, choose Traces and Open example. The example connects an Agents SDK plan to a LangSmith workflow. It can be explored without saving an import.'],
    ['trace-upstream', 'Trace recovery back to the failed tests',
      'Select recovery at step 10 and choose Upstream. Steps 07 and 08 are two failed attempts at one task. Search for “shell failed” to isolate them. Inferred relationships do not extend this path.'],
    ['trace-security', 'Check the access gained at handoff',
      'The recipient gained network and project write access beyond expectations. The example reports network use. Review the linked evidence and unresolved questions in Audit before exporting anything.'],
  ]],
];

const pages = chapters.flatMap(([chapter, entries]) => entries.map(([id, title, caption]) => ({chapter, id, title, caption})));
const links = chapters.map(([name, entries]) => `<a href="#${entries[0][0]}">${name}</a>`).join('');
const sections = [];
for (const [i, { id, chapter, title, caption }] of pages.entries()) {
  const png = await readFile(join(source, id + '.png'));
  if (png.subarray(0, 8).toString('hex') !== '89504e470d0a1a0a') throw new Error('Invalid capture for ' + id);
  const width = png.readUInt32BE(16);
  const height = png.readUInt32BE(20);
  const next = pages[i + 1];
  sections.push(`<section id="${id}" aria-labelledby="title-${id}">
    <div class="notes"><small>${String(i + 1).padStart(2, '0')} / ${pages.length} &nbsp; · &nbsp; ${chapter}</small>
    <h2 id="title-${id}">${title}</h2><p>${caption}</p>
    <div class="steps"><a href="#${pages[i - 1]?.id ?? 'top'}">← ${i ? 'Previous' : 'Start'}</a>
    <a href="#${next?.id ?? 'top'}">${next ? 'Next →' : 'Back to start ↑'}</a></div></div>
    <img width="${width}" height="${height}" alt="AgentBase screenshot — ${title}" src="data:image/png;base64,${png.toString('base64')}">
  </section>`);
}

process.stdout.write(`<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">
<title>AgentBase · Product walkthrough</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#f7f7f4;color:#222722;font:17px/1.55 system-ui,sans-serif}
nav,header,main{max-width:1640px;margin:auto;padding-inline:clamp(20px,5vw,82px)}
nav,.steps{display:flex;align-items:center;gap:12px 24px;flex-wrap:wrap}
nav{padding-block:22px;border-bottom:1px solid #d2d7cf;font-size:15px}
nav strong{font-size:21px;letter-spacing:-.7px;margin-right:auto}
a{color:#8f350d;text-underline-offset:5px;text-decoration-thickness:1px}
a:hover,a:focus-visible{color:#581b02;background:#ffe2cb}
header{padding-block:clamp(30px,5vw,66px)}
h1,h2{line-height:1.1;letter-spacing:-.04em;text-wrap:balance;margin:14px 0}
h1{font-size:clamp(32px,4.5vw,66px)}
h2{font-size:clamp(24px,2.2vw,35px)}
small{font-size:13px;color:#8f350d;font-weight:700;letter-spacing:.06em;text-transform:uppercase}
p{color:#454e48;max-width:70ch}
code{font-size:.93em;background:#e5e9e1;padding:.15em .32em;overflow-wrap:anywhere}
section{display:grid;grid-template-columns:minmax(255px,1fr) minmax(0,3fr);gap:4vw;padding-block:42px;border-top:1px solid #ccd2ca;align-items:start}
img{display:block;width:auto;max-width:100%;height:auto;max-height:86vh;justify-self:center;box-shadow:0 5px 23px #18211912;border:1px solid #d3d7d1;border-radius:8px}
.steps{font-size:15px;margin-top:26px}
@media(max-width:930px){section{grid-template-columns:1fr}nav strong{width:100%}img{max-height:none}.steps{margin-top:12px}}
@media print{@page{size:landscape;margin:12mm}body{background:white;font-size:11pt}nav,.steps{display:none}nav,header,main{padding-inline:0}header{padding-block:24mm}section{break-before:page;grid-template-columns:1fr 3fr;padding-block:12px;gap:8mm}img{max-height:163mm;box-shadow:none}}
</style></head><body id="top">
<nav aria-label="Chapters"><strong>AgentBase</strong>${links}</nav>
<header><small>AgentBase · Linux · Offline walkthrough</small><h1>From settings to a failed run</h1>
<p>Explore twelve screens from separate, disposable projects. The browser checks used synthetic data. The screenshots are static.</p>
<p>To try the workflows in this built checkout, run <code>node scripts/pilot.mjs</code> and open the printed worksheet in a private window. Choose <strong>Practice</strong> to explore on your own.</p></header>
<main>${sections.join('\n')}</main></body></html>`);
