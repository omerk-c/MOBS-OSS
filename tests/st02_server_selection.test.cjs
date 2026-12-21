// Deterministic tests of the production TS state machine. No DOM, network, timers,
// JVM, or real Tauri IPC; use the repository's existing TypeScript dependency.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const ts = require('typescript');
const filename = path.join(__dirname, '../src/lib/serverDetails.ts');
const compiled = ts.transpileModule(fs.readFileSync(filename, 'utf8'), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
}).outputText;
const moduleFixture = { exports: {} };
new Function('module', 'exports', compiled)(moduleFixture, moduleFixture.exports);
const { ServerDetails } = moduleFixture.exports;

function fixture() {
  const requests = [];
  const call = (name, args) => new Promise((resolve, reject) => {
    requests.push({ name, args, resolve, reject });
  });
  const details = new ServerDetails(call);
  const cleanup = details.activate();
  const snapshot = () => details.getSnapshot();
  const request = (name, id, index = -1) => {
    const matching = requests.filter(r => r.name === name && (r.args.id ?? r.args.serverId) === id);
    const found = matching.at(index);
    assert.ok(found, name + ' ' + id);
    return found;
  };
  const mutations = () => requests.filter(r => ['write_properties', 'remove_mod'].includes(r.name));
  const flush = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };
  const load = async (id, motd, files = ['shared.jar']) => {
    request('read_properties', id).resolve({ values: { motd } });
    request('list_installed_mods', id).resolve(files);
    await flush();
  };
  return { details, cleanup, snapshot, request, mutations, load, flush, requests };
}

test('ST02-05: dirty selection warning, failed/delayed B, and same-name mod never target B from A', async () => {
  const f = fixture(), d = f.details;
  assert.equal(d.select('A'), true);
  await f.load('A', 'A');
  const a = f.snapshot();
  d.edit(a.scope, 'motd', 'A draft');
  let warnings = 0;
  assert.equal(d.select('B', () => { warnings++; return false; }), false);
  assert.equal(warnings, 1);
  assert.equal(f.snapshot().scope.serverId, 'A');
  assert.equal(f.snapshot().props.value.values.motd, 'A draft');
  const dirtyA = f.snapshot();
  assert.equal(d.select('B', () => { warnings++; return true; }), true);
  assert.equal(warnings, 2);
  const bLoading = f.snapshot();
  assert.equal(bLoading.scope.serverId, 'B');
  assert.equal(bLoading.props.status, 'loading');
  assert.equal(bLoading.mods.status, 'loading');
  assert.equal('value' in bLoading.props, false);
  assert.equal('value' in bLoading.mods, false);
  assert.equal(await d.save(dirtyA.scope, dirtyA.props), 'stale');
  assert.equal(await d.remove(a.scope, a.mods, 'shared.jar'), false);
  assert.equal(await d.save(bLoading.scope, bLoading.props), 'stale');
  assert.equal(await d.remove(bLoading.scope, bLoading.mods, 'shared.jar'), false);
  f.request('read_properties', 'B').reject(new Error('B properties failed'));
  f.request('list_installed_mods', 'B').reject(new Error('B mods failed'));
  await f.flush();
  const bError = f.snapshot();
  assert.equal(bError.props.status, 'error');
  assert.equal(bError.mods.status, 'error');
  assert.equal(await d.save(bError.scope, bError.props), 'stale');
  assert.equal(await d.remove(bError.scope, bError.mods, 'shared.jar'), false);
  assert.equal(f.mutations().length, 0);

  const read = d.retryProps(bError.scope, bError.props);
  const mods = d.retryMods(bError.scope, bError.mods);
  await f.load('B', 'B', ['shared.jar', 'b.jar']);
  await Promise.all([read, mods]);
  const b = f.snapshot();
  assert.equal(b.props.value.values.motd, 'B');
  assert.equal(await d.remove(a.scope, a.mods, 'shared.jar'), false);
  d.edit(b.scope, 'motd', 'B draft');
  const beforeRetry = f.requests.length;
  await Promise.all([d.retryProps(bError.scope,bError.props),d.retryMods(bError.scope,bError.mods)]);
  assert.equal(f.requests.length,beforeRetry);
  assert.equal(f.snapshot().props.value.values.motd,'B draft');
  const save = d.save(b.scope, f.snapshot().props);
  assert.deepEqual(f.request('write_properties', 'B').args, {
    id: 'B', changes: { motd: 'B draft' }, confirmOffline: false,
  });
  f.request('write_properties', 'B').resolve();
  assert.equal(await save, 'saved');
  assert.equal(f.snapshot().props.value.initial.motd, 'B draft');
  const bReady = f.snapshot();
  assert.equal(await d.remove(bReady.scope, bReady.mods, 'a-only.jar'), false);
  const removal = d.remove(bReady.scope, bReady.mods, 'shared.jar');
  assert.deepEqual(f.request('remove_mod', 'B').args, { serverId: 'B', filename: 'shared.jar' });
  f.request('remove_mod', 'B').resolve();
  await f.flush();
  f.request('list_installed_mods', 'B').resolve(['b.jar']);
  assert.equal(await removal, true);
  assert.deepEqual(f.snapshot().mods.value, ['b.jar']);
  assert.deepEqual(f.mutations().map(r => r.args.id ?? r.args.serverId), ['B', 'B']);
  f.cleanup();
});

test('ST02-05: A → B → A invalidates every previous request, including stale success and stale failure', async () => {
  const f = fixture(), d = f.details;
  d.select('A');
  const a1 = f.snapshot();
  d.select('B');
  d.select('A');
  const a2 = f.snapshot();
  assert.notEqual(a1.scope, a2.scope);
  await f.load('A', 'A newest', ['new.jar']);
  f.request('read_properties', 'A', 0).resolve({ values: { motd: 'old A' } });
  f.request('list_installed_mods', 'A', 0).reject(new Error('old A failure'));
  f.request('read_properties', 'B').reject(new Error('old B failure'));
  f.request('list_installed_mods', 'B').resolve(['b.jar']);
  await f.flush();
  assert.equal(f.snapshot().props.value.values.motd, 'A newest');
  assert.deepEqual(f.snapshot().mods.value, ['new.jar']);
  d.edit(a1.scope, 'motd', 'stale edit');
  assert.equal(f.snapshot().props.value.values.motd, 'A newest');
  assert.equal(await d.save(a1.scope, a1.props), 'stale');
  assert.equal(f.mutations().length, 0);

  // Two same-selection refreshes, reversed completion order.
  const oldRefresh = d.loadMods(a2.scope);
  const newRefresh = d.refreshModsFor('A');
  f.request('list_installed_mods', 'A').resolve(['latest.jar']);
  await newRefresh;
  f.request('list_installed_mods', 'A', -2).resolve(['outdated.jar']);
  await oldRefresh;
  assert.deepEqual(f.snapshot().mods.value, ['latest.jar']);
  f.cleanup();
});

test('ST02-05: a save or remove already sent for A never overwrites B; installation refresh is target-scoped', async () => {
  const f = fixture(), d = f.details;
  d.select('A');
  await f.load('A', 'A');
  const a = f.snapshot();
  d.edit(a.scope, 'motd', 'A edited');
  const saving = d.save(a.scope, f.snapshot().props);
  assert.equal(await d.save(a.scope, f.snapshot().props), 'stale');
  const removal = d.remove(a.scope, a.mods, 'shared.jar');
  d.select('B', () => true);
  await f.load('B', 'B', ['shared.jar', 'b.jar']);
  f.request('write_properties', 'A').resolve();
  f.request('remove_mod', 'A').resolve();
  await Promise.all([saving, removal]);
  const b = f.snapshot();
  assert.equal(b.props.value.initial.motd, 'B');
  assert.deepEqual(b.mods.value, ['shared.jar', 'b.jar']);
  const count = f.requests.length;
  await d.refreshModsFor('A');
  assert.equal(f.requests.length, count);
  assert.deepEqual(f.mutations().map(r => r.args.id ?? r.args.serverId), ['A', 'A']);
  f.cleanup();
});

test('ST02-05: completion after returning to A initiates a fresh owned read, never reuses an old result', async () => {
  const f = fixture(), d = f.details;
  d.select('A');
  await f.load('A', 'A');
  const a = f.snapshot();
  d.edit(a.scope, 'motd', 'A saved');
  const saving = d.save(a.scope, f.snapshot().props);
  const removing = d.remove(a.scope, a.mods, 'shared.jar');
  d.select('B', () => true);
  d.select('A');
  await f.load('A', 'pre-write A');
  const returning=f.snapshot();
  d.edit(returning.scope,'motd','must not edit while previous write pending');
  assert.equal(f.snapshot().props.value.values.motd,'pre-write A');
  assert.equal(await d.save(returning.scope,returning.props),'stale');
  assert.equal(await d.remove(returning.scope,returning.mods,'shared.jar'),false);
  f.request('write_properties', 'A').resolve();
  f.request('remove_mod', 'A').resolve();
  await f.flush();
  assert.equal(f.snapshot().props.status, 'loading');
  assert.equal(f.snapshot().mods.status, 'loading');
  await f.load('A', 'A saved', []);
  await Promise.all([saving, removing]);
  assert.equal(f.snapshot().props.value.initial.motd, 'A saved');
  assert.deepEqual(f.snapshot().mods.value, []);
  f.cleanup();
});

test('ST02-05: unmount invalidates reads and mutation completions, including StrictMode remount', async () => {
  const f = fixture(), d = f.details;
  let notices = 0;
  const unsub = d.subscribe(() => notices++);
  d.select('A');
  const a = f.snapshot();
  f.cleanup();
  const before = notices, count = f.requests.length;
  f.request('read_properties', 'A').resolve({ values: { motd: 'unmounted' } });
  f.request('list_installed_mods', 'A').resolve(['old.jar']);
  await f.flush();
  assert.equal(notices, before);
  assert.equal(await d.save(a.scope, a.props), 'stale');
  assert.equal(await d.remove(a.scope, a.mods, 'old.jar'), false);
  assert.equal(f.requests.length, count);

  const cleanup = d.activate();
  await f.load('A', 'mounted again', ['new.jar']);
  assert.notEqual(f.snapshot().scope, a.scope);
  const current = f.snapshot();
  d.edit(current.scope, 'motd', 'saved');
  const writing = d.save(current.scope, f.snapshot().props);
  const removing = d.remove(current.scope, current.mods, 'new.jar');
  cleanup();
  const afterCleanup = notices, afterCount = f.requests.length;
  f.request('write_properties', 'A').resolve();
  f.request('remove_mod', 'A').resolve();
  await Promise.all([writing, removing]);
  assert.equal(notices, afterCleanup);
  assert.equal(f.requests.length, afterCount);
  unsub();
});

test('ST02-05: failed writes preserve the owned draft; failed list refresh locks stale removal', async () => {
  const f = fixture(), d = f.details;
  d.select('A');
  await f.load('A', 'A');
  const a = f.snapshot();
  d.edit(a.scope, 'motd', 'unsaved A');
  const saving = d.save(a.scope, f.snapshot().props);
  f.request('write_properties', 'A').reject(new Error('write refused'));
  await assert.rejects(saving, /write refused/);
  assert.equal(f.snapshot().props.value.initial.motd, 'A');
  assert.equal(f.snapshot().props.value.values.motd, 'unsaved A');
  assert.equal(d.hasDirty(), true);
  assert.equal(d.select('A', () => { throw Error('same server prompted'); }), true);
  const refresh = d.refreshModsFor('A');
  assert.equal(await d.remove(a.scope, a.mods, 'shared.jar'), false);
  f.request('list_installed_mods', 'A').reject(new Error('list refresh refused'));
  await refresh;
  assert.equal(f.snapshot().mods.status, 'error');
  assert.equal(await d.remove(a.scope, a.mods, 'shared.jar'), false);
  assert.equal(f.mutations().length, 1);
  assert.equal(d.select('', () => false), false);
  assert.equal(d.select('', () => true), true);
  assert.equal(f.snapshot().props.status, 'idle');
  assert.equal(f.snapshot().mods.status, 'idle');
  f.cleanup();
});

test('ST02-05: effect cleanup followed by activation still rejects unresolved old reads', async () => {
  const f = fixture(), d = f.details;
  d.select('A');
  const old=f.snapshot();
  f.cleanup();
  const cleanup=d.activate();
  await f.load('A','fresh after activation',['fresh.jar']);
  f.request('read_properties','A',0).resolve({values:{motd:'old before cleanup'}});
  f.request('list_installed_mods','A',0).resolve(['old.jar']);
  await f.flush();
  assert.notEqual(f.snapshot().scope,old.scope);
  assert.equal(f.snapshot().props.value.values.motd,'fresh after activation');
  assert.deepEqual(f.snapshot().mods.value,['fresh.jar']);
  cleanup();
});
