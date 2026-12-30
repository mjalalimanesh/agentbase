import assert from 'node:assert/strict';
import { join } from 'node:path';
import { isolatedHome, put } from './lib/fixtures.mjs';
import { withCli } from './lib/cli-fixture.mjs';
import { binary } from './lib/worker.mjs';
import { example, traceClient } from './lib/traces.mjs';

if (process.platform !== 'win32') await isolatedHome(async fixture => {
  await put(join(fixture.projects,'example-two/package.json'),{});
  const env = {AGENTBASE_BIN:binary};
  let before, stored, a, main, batch, project;
  await withCli(fixture, async ({request}) => {
    const { projects } = await request('/api/projects');
    main = projects.find(p => p.path === fixture.project).id;
    const x = traceClient(request,main);
    const other = traceClient(request,projects.find(p => p.id !== main).id);
    const index = await x.list();
    assert.equal(index.version,1);
    assert.equal(index.records.length,0);
    project = index.project;
    const foreign = (await other.list()).project;
    assert.notEqual(project,foreign);
    const data=JSON.parse(example);
    data.sources[0].spans[0].span_data.name='PRIVATE-ACTOR';
    data.sources[1].spans[2].inputs={prompt:'PRIVATE-TEXT'};
    data.sources[1].spans[2].error='PRIVATE-ERROR';
    data.extra = fixture.project;
    batch={project,keepDays:7,reviewSensitive:true,document:JSON.stringify(data)};
    for (const [suffix,method] of [['','GET'],['','DELETE'],['/query','POST'],['/preview','POST'],['/import','POST']]) {
      await request(x.path+suffix,{method,auth:false,status:401});
    }
    await request(x.path,{headers:{origin:'https://foreign.invalid'},status:403});
    await x.preview({...batch,reviewSensitive:false},403);
    await x.preview({...batch,keepDays:90},422);
    await x.preview({...batch,document:'{}'},422);
    const error=await x.preview({...batch,document:'{"PRIVATE-TEXT":'},422);
    assert.ok(!JSON.stringify(error).includes('PRIVATE'));
    const p=await x.preview(batch);
    assert.equal(p.change,'create');
    assert.equal(p.addedSpans,12);
    assert.equal(p.report.security.incidents.length,1);
    assert.equal(p.report.graph.gaps[0].reason,'unobservedHandoff');
    assert.ok(!JSON.stringify(p).includes('PRIVATE'));
    assert.ok(!JSON.stringify(p).includes(fixture.root));
    assert.equal((await x.list()).records.length,0);
    await request(x.path+'/import',{method:'POST',body:{batch,review:p.review},status:400});
    await x.store({...batch,keepDays:30},p.review,409);
    await other.preview(batch,403);
    await other.store(batch,p.review,403);
    await other.store({...batch,project:foreign},p.review,409);
    stored=await x.store(batch,p.review);
    assert.equal(stored.spans,12);
    assert.deepEqual(await x.store(batch,p.review),stored);
    assert.equal((await x.preview(batch)).change,'replay');
    assert.equal((await x.list()).records.length,1);
    await other.read(project,stored.id,403);
    await other.read(foreign,stored.id,404);
    await other.remove(project,stored,403);
    await other.remove(foreign,stored,404);
    before=await x.read(project,stored.id);
    assert.deepEqual(before.report,p.report);
    assert.equal(before.summary.failures,3);
    assert.equal(before.report.analysis.charges.tokens.value,400);
    assert.ok(before.report.audit.includes('UnexpectedExpansion'));
    assert.ok(!before.report.audit.includes('PRIVATE'));
    assert.equal((await other.list()).records.length,0);
    a=x.path;
  },env);

  await withCli(fixture, async ({request}) => {
    const x=traceClient(request,main);
    assert.deepEqual(await x.read(project,stored.id),before);
    const body=JSON.parse(example);
    body.sources=body.sources.map(s => ({...s,spans:[]}));
    body.details=[];
    body.findings=[{
      source:'external-sensor',id:'new',span:'worker/report',atMs:1767225609200,
      signal:'untrustedInput',severity:'medium',untrusted:'PRIVATE',
    }];
    body.links=[];
    const supplemental={...batch,document:JSON.stringify(body),keepDays:30};
    const p=await x.preview(supplemental);
    assert.equal(p.change,'extend');
    assert.equal(p.addedSpans,0);
    assert.equal(p.addedFindings,1);
    assert.equal(p.keepDays,7);
    const extended=await x.store(supplemental,p.review);
    assert.equal(extended.expiresAt,stored.expiresAt);
    await x.remove(project,stored,409);
    await request(a,{method:'DELETE',body:{project,id:extended.id,revision:extended.revision},status:400});
    assert.deepEqual(await x.remove(project,extended),{deleted:true});
    await x.read(project,stored.id,404);
    await x.store(supplemental,p.review,409);
    assert.equal((await x.list()).records.length,0);
    const restore=await x.preview(batch);
    const recovered=await x.store(batch,restore.review);
    assert.deepEqual((await x.read(project,recovered.id)).report,before.report);
    await x.remove(project,extended,409);
    await put(join(fixture.home,'.skillhub/trusted-dirs.json'),[]);
    await request(a,{status:403});
  },env);
  console.log('Trace API passed for consent, preview, cross-project denial, replay, late findings, restart, deletion and recovery.');
});
