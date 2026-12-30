import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { projectBrowser } from './lib/project-browser.mjs';
import { example, traceClient } from './lib/traces.mjs';

if (process.platform !== 'win32') await projectBrowser(async fixture => {
  const { page, request, id, goto, show, main, btn, dialog, act, mobile, capture, width } = fixture;
  const client = traceClient(request,id);
  const endpoint='**/api/agentbase/projects/*/traces/v1';
  const map = main.getByRole('region',{name:'Relationship map'});
  const timeline = main.getByRole('region',{name:'Trace timeline'});
  const details = main.getByRole('region',{name:'Step evidence'});
  const nav = main.getByRole('navigation',{name:'Trace views'});
  const filter = main.getByRole('region',{name:'Find trace steps'});
  const search = filter.getByRole('searchbox');
  const scope = filter.getByRole('combobox');
  const visibleSteps = async (panel,expected) => {
    const names = await panel.getByRole('button',{name:/^Step /}).evaluateAll(rows => rows.map(row => row.getAttribute('aria-label')));
    assert.deepEqual(names.map(name => Number(name.split(' ')[1])),expected);
  };
  const view = name => nav.getByRole('button',{name,exact:true}).click();
  const center = () => nav.evaluate(el => el.scrollIntoView({block:'start'}));
  const attach = value => dialog.getByLabel('Trace file',{exact:true}).setInputFiles({
    name:'example.json',mimeType:'application/json',buffer:Buffer.from(value),
  });
  await page.route(endpoint, route => route.fulfill({status:503,json:{}}));
  await goto('traces');
  await show(/Workflow traces unavailable/);
  await page.unroute(endpoint);
  let resume;
  const waiting = new Promise(resolve => {resume=resolve;});
  await page.route(endpoint,async route => {await waiting; await route.continue();});
  await btn('Retry traces').click();
  await show('Checking saved traces…');
  resume();
  await show('Investigate a failed workflow');
  await page.unroute(endpoint);
  await capture('trace-empty');
  await btn('Review file').click();
  await attach('{"PRIVATE-RAW":');
  await act('Preview locally');
  await dialog.getByRole('alert').waitFor();
  assert.ok(!(await dialog.innerText()).includes('PRIVATE'));
  await act('Cancel');
  await btn('Open example').click();
  await show('Example preview');
  assert.equal((await client.list()).records.length,0);
  assert.equal(await map.getByRole('button',{name:/^Step /}).count(),12);
  await show(/The handoff has no recorded recipient/);
  await capture('trace-preview');
  await map.getByLabel('Show inferred').check();
  await map.getByRole('button',{name:/^Step .* Release Handoff/}).click();
  await details.getByText(/The handoff has no recorded recipient/).waitFor();
  await details.getByText(/Inferred links/).waitFor();
  await center();
  await capture('trace-map');
  await map.getByRole('button',{name:'Zoom out'}).click();
  await map.getByRole('button',{name:'Reset zoom'}).click();

  // The inferred delivery is visible on the map, but never propagates work.
  await scope.selectOption('downstream');
  await visibleSteps(map,[11]);
  await scope.selectOption('gap');
  await visibleSteps(map,[11]);
  await scope.selectOption('failure');
  await visibleSteps(map,[4,7,8]);
  await search.fill('shell failed');
  await visibleSteps(map,[7,8]);
  await search.press('Enter');
  await map.getByRole('button',{name:/^Step 08 /,pressed:true}).waitFor();
  await search.press('Shift+Enter');
  await map.getByRole('button',{name:/^Step 07 /,pressed:true}).waitFor();
  await scope.selectOption('task');
  assert.equal(await search.inputValue(),'');
  await visibleSteps(map,[7,8]);
  await btn('Next matching step').click();
  await show('Task at step 07.');
  await view('Timeline');
  await visibleSteps(timeline,[7,8]);
  await timeline.getByRole('button',{name:/^Step 08 Test, Failed, 1 s/,pressed:true}).waitFor();
  await btn('Previous matching step').click();
  await timeline.getByRole('button',{name:/^Step 07 Test, Failed, 800 ms/,pressed:true}).waitFor();
  await scope.selectOption('downstream');
  await visibleSteps(timeline,[7,8,10]);
  await timeline.getByRole('button',{name:/^Step 10 /}).click();
  await scope.selectOption('upstream');
  await visibleSteps(timeline,[1,3,4,7,8,10]);
  await view('Map');
  await center();
  await capture('trace-upstream');
  await visibleSteps(map,[1,3,4,7,8,10]);
  await search.fill('PRIVATE-LOOKUP');
  await show(/No matching steps/);
  assert.equal(await details.count(),0);
  assert.ok(!page.url().includes('PRIVATE'));
  await search.press('Escape');
  await search.fill('07');
  await visibleSteps(map,[7]);
  // A cited endpoint outside the search clears filters and stays selected.
  await details.getByRole('button',{name:'08 Test',exact:true}).click();
  await map.getByRole('button',{name:/^Step 08 /,pressed:true}).waitFor();
  assert.equal(await search.inputValue(),'');
  await map.getByRole('button',{name:/^Step .* Release Handoff/}).click();
  await view('Timeline');
  assert.equal(await timeline.getByRole('button',{name:/Release/,pressed:true}).count(),1);
  await timeline.getByRole('button',{name:/Test, Failed/}).first().click();
  await details.getByText(/Test · Shell/).waitFor();
  await center();
  await capture('trace-timeline');
  await view('Diagnostics');
  await show('Repeated failures');
  await show('Coordination delay');
  await center();
  await capture('trace-diagnostics');
  await main.getByRole('button',{name:/^\d+ Test$/}).first().click();
  await details.getByText(/Test · Shell/).waitFor();
  await view('Security');
  await show('The recipient reported using an unexpected grant.');
  await show(/Sensitive access/);
  await main.locator('summary').filter({hasText:/Follow \d+ recorded/}).click();
  await center();
  await capture('trace-security');
  await view('Audit');
  const text = await main.locator('pre').innerText();
  assert.ok(!text.includes('Synthetic failure'));
  assert.match(text,/UnobservedHandoff/);
  assert.match(text,/DependencyWait · spans .* · link .* · 1300 ms/);
  assert.match(text,/RepeatedFailure · spans /);
  assert.ok(!text.includes('check-1'));
  const result = page.waitForEvent('download');
  await btn('Download audit').click();
  const download=await result;
  assert.equal((await readFile(await download.path(),'utf8')).trim(),text.trim());
  const incidentSpan = text.match(/RepeatedFailure · spans ([a-f0-9]{16})/)[1];
  await view('Map');
  await search.fill('#'+incidentSpan);
  await visibleSteps(map,[7]);
  await btn('Clear filters').click();
  await btn('Save trace').click();
  await act('Cancel');
  assert.equal((await client.list()).records.length,0);
  await btn('Save trace').click();
  await act('Save locally');
  await btn('Delete trace').waitFor();
  assert.equal((await client.list()).records.length,1);
  await page.reload();
  await btn('Delete trace').waitFor();
  await mobile();
  await center();
  await capture('trace-mobile');
  for (const label of ['Timeline','Diagnostics','Security','Audit']) {await view(label);await width();}
  await btn('All traces').click();
  await show(/1 of 24 traces/);
  await btn('Open example').click();
  await show('Already saved. No changes.');
  await btn('Open saved trace').click();
  await btn('Delete trace').click();
  await act('Delete permanently');
  await show('Investigate a failed workflow');
  assert.equal((await client.list()).records.length,0);

  // A second client saves part of the same workflow during file review.
  const updated = JSON.parse(example);
  updated.traceId = 'other-tab';
  await btn('Review file').click();
  await attach(JSON.stringify(updated));
  await dialog.getByRole('combobox').selectOption('30');
  await act('Preview locally');
  await btn('Save trace').click();
  const competing = {
    project:(await client.list()).project,keepDays:1,reviewSensitive:true,
    document:JSON.stringify({...updated,findings:[]}),
  };
  const preview = await client.preview(competing);
  const first = await client.store(competing,preview.review);
  await act('Save locally');
  await show('Check the latest trace before saving');
  assert.equal(await btn('Save trace').count(),0);
  assert.equal(await map.count(),0);
  await btn('Review again').click();
  await show(/0 new spans .* 2 new findings/);
  assert.deepEqual((await client.list()).records,[first]);
  await btn('Save evidence').click();
  await dialog.getByText(/existing trace still expires/).waitFor();
  await act('Save locally');
  await btn('Delete trace').waitFor();
  const latest = (await client.list()).records[0];
  assert.equal(latest.expiresAt,first.expiresAt);
  assert.notEqual(latest.revision,first.revision);

  // The original delete dialog cannot remove a newer revision.
  await btn('Delete trace').click();
  updated.findings.push({...updated.findings[0],id:'extra-signal'});
  const late = {...competing,document:JSON.stringify(updated)};
  const added = await client.store(late,(await client.preview(late)).review);
  await act('Delete permanently');
  await main.getByRole('alert').first().waitFor();
  assert.deepEqual((await client.list()).records,[added]);
  await btn('Delete trace').click();
  await act('Delete permanently');
  await show('Investigate a failed workflow');

  // Losing the response after a committed save should offer a fresh preview,
  // never replay the mutation. It can discover and open the saved record.
  let posted=0;
  let accepted;
  await page.route(endpoint+'/import', async route => {
    posted++;
    accepted = (await route.fetch()).status();
    await route.abort('failed');
  });
  await btn('Open example').click();
  await btn('Save trace').click();
  await act('Save locally');
  await btn('Review again').click();
  await show('Already saved. No changes.');
  assert.equal(posted,1);
  assert.equal(accepted,200);
  await page.unroute(endpoint+'/import');
  await btn('Open saved trace').click();
  await btn('Delete trace').click();
  await act('Delete permanently');
  await show('Investigate a failed workflow');

  const timed = {version:1,traceId:'timing',observedThroughMs:18000,sources:[
    {id:'a',traceId:'scope',format:'agentbase',spans:[
      {id:'entry',parentId:null,role:'workflow',outcome:'finished',startMs:1000,endMs:5000},
      {id:'nested',parentId:'entry',role:'tool',outcome:'finished',startMs:1400,endMs:1800},
      {id:'open',parentId:null,role:'agent',outcome:'open',startMs:1700},
      {id:'closing',parentId:null,role:'check',outcome:'succeeded',startMs:9000,endMs:10000},
    ]},
  ],details:[
    {span:'a/open',lastProgressMs:4300,budgetMs:5000,runtime:'codex'},
    {span:'a/closing',stage:'review'},
  ]};
  await btn('Review file').click();
  await attach(JSON.stringify(timed));
  await act('Preview locally');
  await show('File preview');
  await view('Timeline');
  await timeline.getByText(/4 s uncovered · 1 interval/).click();
  await show(/\+4 s to \+8 s/);
  await timeline.getByRole('button',{name:'04 Review',exact:true}).click();
  await details.getByText(/Review · Check/).waitFor();
  assert.equal(await timeline.getByRole('button',{name:/Step 04 Review/,pressed:true}).count(),1);
  await timeline.getByRole('button',{name:'01 Workflow',exact:true}).click();
  await details.getByRole('heading',{name:'Workflow',exact:true}).waitFor();
  await capture('trace-uncovered');
  await view('Diagnostics');
  await show('Possible stall');
  await btn('03 Agent').click();
  await details.getByText('Reported runtime · codex').waitFor();
  await details.getByText(/Inactivity budget 5 s/).waitFor();
  await width();
  await view('Audit');
  assert.match(await main.locator('pre').innerText(),/4000 to 8000 · after .* · before /);
  await btn('All traces').click();

  const conflicted = JSON.parse(example);
  conflicted.links.push({id:'conflict',kind:'handoff',from:conflicted.links[0].via,
    to:'worker/reviewer',expectedGrants:['admin']});
  await btn('Review file').click();
  await attach(JSON.stringify(conflicted));
  await act('Preview locally');
  await show('File preview');
  await main.locator('summary').filter({hasText:'Evidence gaps'}).click();
  await show('Expected grants · Admin');
  await show(/recipient or expected grants conflict/);
  await view('Security');
  await show('Handoffs and delegations · 1');
  assert.ok(!(await main.innerText()).includes('using an unexpected grant'));
  await width();
  await btn('All traces').click();
  await show('Investigate a failed workflow');

  // Maximum-size trace with a deep branch on a narrow screen.
  const large = {version:1,traceId:'large',sources:[
    {id:'a',traceId:'flow',format:'agentbase',spans:Array.from({length:192},(_,i) => ({
      id:'s'+i,parentId:i===0?null:'s'+(i-1),role:'agent',startMs:i,endMs:400-i,outcome:'finished',
    }))},
  ]};
  await btn('Review file').click();
  await attach(JSON.stringify(large));
  await act('Preview locally');
  await show('File preview');
  await btn('Previous matching step').click();
  const last = map.getByRole('button',{name:/Step 192 /,pressed:true});
  await last.waitFor();
  await page.waitForFunction(() => {
    const box = document.querySelector('[aria-label="Scrollable workflow graph"]');
    if (!box) return false;
    const selected = box.querySelector('[aria-pressed="true"]')?.getBoundingClientRect();
    return selected && selected.right <= box.getBoundingClientRect().right + 1;
  });
  await width();
  await view('Timeline');
  await timeline.getByRole('button',{name:/Step 192 /,pressed:true}).waitFor();
  await search.fill('192');
  await visibleSteps(timeline,[192]);
  await timeline.getByRole('button',{name:/Step 192 Agent, Finished, 18 ms/,pressed:true}).waitFor();
  await width();
  await btn('All traces').click();

  const external = JSON.parse(example);
  external.traceId='PRIVATE-EXAMPLE';
  external.sources[1].spans[2].inputs={message:'PRIVATE-FIXTURE'};
  await btn('Review file').click();
  await attach(JSON.stringify(external));
  await dialog.getByRole('combobox').selectOption('1');
  await act('Preview locally');
  await show('File preview');
  await btn('Save trace').click();
  await dialog.getByText(/expires after 1 day/).waitFor();
  await act('Save locally');
  await btn('Delete trace').waitFor();
  const { records, project } = await client.list();
  assert.equal(records[0].keepDays,1);
  assert.ok(!(await main.innerText()).includes('PRIVATE'));
  await client.remove(project,records[0]);
  await page.reload();
  await show(/Trace unavailable/);
  await btn('All traces').click();
  await show(/0 of 24/);
  await width();
  console.log('Trace graph, evidence, selection, diagnostics, audit, recovery, privacy and narrow view passed.');
});
