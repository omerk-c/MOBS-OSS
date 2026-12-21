// Real production TS state machine, existing TypeScript dependency and fake IPC.
// No timers, network, Tauri, real server data or additional dependencies.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const ts = require('typescript');
const compiled = ts.transpileModule(fs.readFileSync(path.join(__dirname, '../src/lib/pluginDetails.ts'), 'utf8'), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
}).outputText;
const mod = { exports: {} };
new Function('module', 'exports', compiled)(mod, mod.exports);
const { PluginDetails } = mod.exports;

const plugin = (project, filename = 'shared.jar', enabled = true) => ({
  project_id: project, filename, enabled, managed: true, version_id: project + '-v1', version_number: '1',
});
const update = p => ({
  project_id: p.project_id, filename: p.filename, current_version: p.version_number,
  available_version: '2', version_id: p.project_id + '-v2',
});
const plan = (id, project, version = project + '-v2') => ({
  server_id: id, project_id: project, version_id: version, version_number: '2',
  filename: 'new.jar', operation: 'update', previous_filename: 'shared.jar',
  previous_version: '1', dependencies: [], warnings: [], fingerprint: id + ':' + version,
});
const a = plugin('proj-A'), b = plugin('proj-B');

function fixture() {
  const requests = [];
  const call = (name, args) => new Promise((resolve, reject) => requests.push({ name, args, resolve, reject }));
  const d = new PluginDetails(call);
  const cleanup = d.activate();
  const view = () => d.getSnapshot();
  const req = (name, id, index = -1) => {
    const found = requests.filter(r => r.name === name && r.args.serverId === id).at(index);
    assert.ok(found, name + ' ' + id);
    return found;
  };
  const flush = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };
  const load = async (id, items, index = -1) => { req('list_installed_plugins', id, index).resolve(items); await flush(); };
  const writes = () => requests.filter(r => ['install_plugin', 'manage_plugin'].includes(r.name));
  const scope = (serverId, generation = 1) => ({ serverId, generation });
  return { d, cleanup, view, req, load, flush, writes, scope, requests };
}

test('ST02-06: detail A and target B never share lists, including B loading/error and identical filenames', async () => {
  const f = fixture(), d = f.d;
  d.selectTarget('A');
  await f.load('A', [a]);
  const oldA = f.view();
  const detailA = f.scope('A');
  d.setDetail(detailA);
  d.selectTarget('B');
  const loading = f.view();
  assert.equal(loading.scope.serverId, 'B');
  assert.equal(loading.list.status, 'loading');
  assert.equal(await d.manage(oldA.scope, oldA.list, a.filename, 'remove'), false);
  assert.equal(await d.manage(loading.scope, loading.list, b.filename, 'disable'), false);
  f.req('list_installed_plugins', 'B').reject(new Error('B unavailable'));
  await f.load('A', [a]);
  const failed = f.view();
  assert.equal(failed.detail.scope, detailA);
  assert.deepEqual(failed.detail.list.value, [a]);
  assert.equal(failed.list.status, 'error');
  assert.equal(await d.manage(failed.scope, failed.list, b.filename, 'remove'), false);
  assert.equal(await d.review(failed.scope, failed.list, failed.plan, 'proj-B-v2', 'proj-B'), false);
  assert.equal(f.writes().length, 0);
  const retry = d.refreshTarget(failed.scope, failed.list);
  await f.load('B', [b]);
  await retry;
  assert.deepEqual(f.view().list.value, [b]);
  assert.equal(await d.manage(oldA.scope,oldA.list,a.filename,'disable'),false);
  assert.equal(f.writes().length,0);
  assert.deepEqual(f.view().detail.list.value, [a]);
  const detailB = f.scope('B', 2);
  d.setDetail(detailB);
  await f.load('B', [plugin('detail-only', 'detail.jar')]);
  assert.deepEqual(f.view().list.value, [b]);
  assert.deepEqual(f.view().detail.list.value.map(p => p.filename), ['detail.jar']);
  f.cleanup();
});

test('ST02-06: A→B→A and reversed same-target reads cannot publish stale lists or update results', async () => {
  const f = fixture(), d = f.d;
  d.selectTarget('A');
  const first = f.view();
  d.selectTarget('B');
  d.selectTarget('A');
  const last = f.view();
  assert.notEqual(first.scope, last.scope);
  await f.load('A', [a], -1);
  f.req('list_installed_plugins', 'A', 0).resolve([plugin('old')]);
  f.req('list_installed_plugins', 'B').reject(new Error('old B failure'));
  await f.flush();
  assert.deepEqual(f.view().list.value, [a]);
  let v = f.view();
  const oldUpdates = d.checkUpdates(v.scope, v.list);
  d.selectTarget('B');
  await f.load('B', [b]);
  f.req('check_plugin_updates', 'A').resolve([update(a)]);
  await oldUpdates;
  assert.equal(f.view().updates.status, 'idle');
  assert.deepEqual(f.view().list.value, [b]);
  v = f.view();
  const firstRead = d.refreshTarget(v.scope, v.list);
  const secondRead = d.refreshTarget(v.scope, f.view().list);
  await f.load('B', [b, plugin('latest', 'latest.jar')]);
  await secondRead;
  f.req('list_installed_plugins', 'B', -2).resolve([plugin('stale')]);
  await firstRead;
  assert.equal(f.view().list.value.length, 2);
  assert.equal(await d.manage(v.scope, v.list, b.filename, 'remove'), false);
  assert.equal(f.writes().length, 0);
  f.cleanup();
});

test('ST02-06: update results match list filename/project/version and refresh invalidates in-flight checks', async () => {
  const f = fixture(), d = f.d;
  d.selectTarget('B');
  await f.load('B', [b]);
  let v = f.view();
  const check = d.checkUpdates(v.scope, v.list);
  f.req('check_plugin_updates', 'B').resolve([update(a), {...update(b), filename:'wrong.jar'},
    {...update(b), current_version:'old'}, update(b)]);
  await check;
  v = f.view();
  assert.deepEqual(v.updates.value, [update(b)]);
  assert.equal(await d.reviewUpdate(v.scope, v.list, v.updates, v.plan, update(a)), false);
  const oldResult = v.updates.value[0];
  const second = d.checkUpdates(v.scope, v.list);
  const refresh = d.refreshTarget(v.scope, v.list);
  await f.load('B', [b]);
  await refresh;
  f.req('check_plugin_updates', 'B').resolve([update(b)]);
  await second;
  assert.equal(f.view().updates.status, 'idle');
  assert.equal(await d.reviewUpdate(v.scope, v.list, v.updates, v.plan, oldResult), false);
  assert.equal(f.requests.filter(r => r.name === 'resolve_plugin_install').length, 0);
  f.cleanup();
});

test('ST02-06: installation plans are scoped to target visit, request, version and project', async () => {
  const f = fixture(), d = f.d;
  d.selectTarget('A'); await f.load('A', [a]);
  let v = f.view();
  const oldReview = d.review(v.scope, v.list, v.plan, 'proj-A-v2', 'proj-A');
  d.selectTarget('B'); await f.load('B', [b]);
  d.selectTarget('A'); await f.load('A', [a]);
  f.req('resolve_plugin_install', 'A').resolve(plan('A', 'proj-A'));
  assert.equal(await oldReview, false);
  assert.equal(f.view().plan.status, 'idle');
  v = f.view();
  const invalidReview = d.review(v.scope, v.list, v.plan, 'proj-A-v2', 'proj-A');
  f.req('resolve_plugin_install', 'A').resolve(plan('B', 'proj-A'));
  assert.equal(await invalidReview, false);
  assert.equal(f.view().plan.status, 'error');
  assert.equal(await d.commit(f.view().scope, f.view().list, f.view().plan), false);
  v = f.view();
  const wrongVersion = d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A','wrong-version'));
  assert.equal(await wrongVersion,false);
  v=f.view();
  const canceled=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  d.clearPlan(v.scope);
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A'));
  assert.equal(await canceled,false);
  v=f.view();
  const review=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A'));
  assert.equal(await review,true);
  const approved=f.view();
  d.selectTarget('B');await f.load('B',[b]);
  d.selectTarget('A');await f.load('A',[a]);
  assert.equal(await d.commit(approved.scope,approved.list,approved.plan),false);
  assert.equal(f.writes().length,0);
  f.cleanup();
});

test('ST02-06: update review/commit uses the approved target/fingerprint, refreshes matching lists only', async () => {
  const f=fixture(),d=f.d;
  d.selectTarget('A'); await f.load('A',[a]);
  d.setDetail(f.scope('B')); await f.load('B',[b]);
  let v=f.view();
  const checking=d.checkUpdates(v.scope,v.list);
  f.req('check_plugin_updates','A').resolve([update(a)]);await checking;
  v=f.view();
  const review=d.reviewUpdate(v.scope,v.list,v.updates,v.plan,v.updates.value[0]);
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A'));assert.equal(await review,true);
  v=f.view();
  const committing=d.commit(v.scope,v.list,v.plan);
  assert.deepEqual(f.req('install_plugin','A').args,{serverId:'A',versionId:'proj-A-v2',confirmedFingerprint:'A:proj-A-v2'});
  d.selectTarget('B');await f.load('B',[b]);
  f.req('install_plugin','A').resolve('new.jar');assert.equal(await committing,true);
  assert.deepEqual(f.view().list.value,[b]);
  assert.deepEqual(f.view().detail.list.value,[b]);
  assert.equal(f.requests.filter(r=>r.name==='list_installed_plugins'&&r.args.serverId==='B').length,2);
  assert.equal(f.view().plan.status,'idle');
  f.cleanup();
});

test('ST02-06: remove/disable/enable validate list membership and refresh both matching read models',async()=>{
  const f=fixture(),d=f.d;
  d.selectTarget('A');await f.load('A',[a]);d.setDetail(f.scope('A'));await f.load('A',[a]);
  let v=f.view();
  assert.equal(await d.manage(v.scope,v.list,'missing.jar','remove'),false);
  assert.equal(await d.manage(v.scope,v.list,a.filename,'enable'),false);
  const disabled=plugin('proj-A','shared.jar',false);
  const disable=d.manage(v.scope,v.list,a.filename,'disable');
  assert.equal(await d.manage(v.scope,v.list,a.filename,'remove'),false);
  assert.equal(f.req('manage_plugin','A').args.action,'disable');
  f.req('manage_plugin','A').resolve();await f.flush();
  await f.load('A',[disabled],-2);await f.load('A',[disabled],-1);
  assert.equal(await disable,true);
  assert.deepEqual(f.view().list.value,[disabled]);assert.deepEqual(f.view().detail.list.value,[disabled]);
  v=f.view();const enabling=d.manage(v.scope,v.list,a.filename,'enable');
  f.req('manage_plugin','A').resolve();await f.flush();
  await f.load('A',[a],-2);await f.load('A',[a],-1);assert.equal(await enabling,true);
  v=f.view();const removing=d.manage(v.scope,v.list,a.filename,'remove');
  d.selectTarget('B');await f.load('B',[b]);
  f.req('manage_plugin','A').resolve();await f.flush();await f.load('A',[]);
  assert.equal(await removing,true);
  assert.deepEqual(f.view().list.value,[b]);assert.deepEqual(f.view().detail.list.value,[]);
  assert.equal(f.view().updates.status,'idle');
  assert.deepEqual(f.writes().map(r=>r.args.action),['disable','enable','remove']);
  f.cleanup();
});

test('ST02-06: detail ABA, unmount and reactivation invalidate both read models and stale mutations',async()=>{
  const f=fixture(),d=f.d;let notices=0;
  const unsub=d.subscribe(()=>notices++);
  d.selectTarget('A');d.setDetail(f.scope('A'));
  d.setDetail(f.scope('B',2));d.setDetail(f.scope('A',3));
  const old=f.view();f.cleanup();
  const before=notices,count=f.requests.length;
  f.req('list_installed_plugins','A',0).resolve([a]);
  f.req('list_installed_plugins','A',1).resolve([plugin('old-detail')]);
  await f.flush();assert.equal(notices,before);
  assert.equal(await d.manage(old.scope,old.list,a.filename,'remove'),false);
  assert.equal(f.requests.length,count);
  const cleanup=d.activate();d.setDetail(f.scope('A',4));
  await f.load('A',[a],-2);await f.load('A',[a],-1);
  f.req('list_installed_plugins','A',2).resolve([plugin('old-visit')]);
  f.req('list_installed_plugins','B').reject(new Error('stale B'));
  await f.flush();
  assert.notEqual(f.view().scope,old.scope);assert.deepEqual(f.view().detail.list.value,[a]);
  const v=f.view();const removing=d.manage(v.scope,v.list,a.filename,'remove');
  cleanup();const end=notices,endCount=f.requests.length;
  f.req('manage_plugin','A').resolve();await removing;
  assert.equal(notices,end);assert.equal(f.requests.length,endCount);unsub();
});

test('ST02-06: same-target review supersession, wrong project, refresh and already-installed plans',async()=>{
  const f=fixture(),d=f.d;
  d.selectTarget('A');await f.load('A',[a]);
  let v=f.view();
  const old=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  v=f.view();
  const recent=d.review(v.scope,v.list,v.plan,'proj-A-v3','proj-A');
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A','proj-A-v3'));
  assert.equal(await recent,true);
  f.req('resolve_plugin_install','A',0).resolve(plan('A','proj-A'));
  assert.equal(await old,false);
  assert.equal(f.view().plan.value.version_id,'proj-A-v3');
  v=f.view();const wrong=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  f.req('resolve_plugin_install','A').resolve(plan('A','wrong','proj-A-v2'));
  assert.equal(await wrong,false);assert.equal(f.view().plan.status,'error');
  v=f.view();const unchanged=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  f.req('resolve_plugin_install','A').resolve({...plan('A','proj-A'),operation:'already_installed'});
  assert.equal(await unchanged,true);
  v=f.view();assert.equal(await d.commit(v.scope,v.list,v.plan),false);
  const last=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A'));await last;
  const approved=f.view();
  const reload=d.refreshTarget(approved.scope,approved.list);
  await f.load('A',[a]);await reload;
  assert.equal(await d.commit(approved.scope,approved.list,approved.plan),false);
  assert.equal(f.view().plan.status,'idle');assert.equal(f.writes().length,0);
  f.cleanup();
});

test('ST02-06: returning to the mutation target early cannot use a pre-mutation list, and failures stay scoped',async()=>{
  const f=fixture(),d=f.d;
  d.selectTarget('A');await f.load('A',[a]);
  let v=f.view();const removing=d.manage(v.scope,v.list,a.filename,'remove');
  d.selectTarget('B');await f.load('B',[b]);
  d.selectTarget('A');await f.load('A',[a]);
  v=f.view();assert.equal(await d.manage(v.scope,v.list,a.filename,'disable'),false);
  f.req('manage_plugin','A').reject(new Error('fixture removal failed'));await f.flush();
  assert.equal(f.view().list.status,'loading');
  f.req('list_installed_plugins','A').reject(new Error('fixture reload failed'));
  await assert.rejects(removing,/fixture removal failed/);
  v=f.view();assert.equal(v.list.status,'error');assert.equal(await d.manage(v.scope,v.list,a.filename,'remove'),false);
  const retry=d.refreshTarget(v.scope,v.list);await f.load('A',[a]);await retry;
  v=f.view();assert.equal(d.canManage(v.scope,v.list,a.filename,'remove'),true);
  assert.equal(f.writes().length,1);
  f.cleanup();
});

test('ST02-06: outstanding update and plan responses are ignored after cleanup/reactivation',async()=>{
  const f=fixture(),d=f.d;
  d.selectTarget('A');await f.load('A',[a]);
  let v=f.view();const checking=d.checkUpdates(v.scope,v.list);
  v=f.view();const reviewing=d.review(v.scope,v.list,v.plan,'proj-A-v2','proj-A');
  f.cleanup();const cleanup=d.activate();await f.load('A',[a]);
  f.req('check_plugin_updates','A').resolve([update(a)]);
  f.req('resolve_plugin_install','A').resolve(plan('A','proj-A'));
  await checking;assert.equal(await reviewing,false);
  assert.equal(f.view().updates.status,'idle');assert.equal(f.view().plan.status,'idle');cleanup();
});
