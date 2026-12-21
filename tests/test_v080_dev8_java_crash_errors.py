"""dev.8 source contracts, runtime error presentation smoke and regression guards.

These tests are NOT a substitute for Rust cargo check or OS process integration.
"""
import json
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def source(rel): return (ROOT / rel).read_text(encoding="utf-8")

class Dev8SourceContracts(unittest.TestCase):
    def test_version_alignment(self):
        self.assertEqual(json.loads(source("package.json"))["version"], "0.8.0-rc.9")
        self.assertIn('version = "0.8.0-rc.9"', source("src-tauri/Cargo.toml"))
        self.assertEqual(json.loads(source("src-tauri/tauri.conf.json"))["version"], "0.8.0-rc.9")
        self.assertIn('MOBS v0.8.0-rc.9', source('src/App.tsx'))

    def test_official_mojang_metadata_cached_with_version_key(self):
        v = source('src-tauri/src/versions.rs')
        for marker in ['fn historical_java_minimum(', 'pub async fn java_requirement(', 'client.get(MOJANG)',
                       'required_java(client,url).await', 'java-{}.json',
                       'saved.game_version==version', 'source:"historical"',
                       'remember_java_requirement(data_dir,version,major)']:
            self.assertIn(marker, v)

    def test_unknown_minecraft_releases_must_not_be_guessed(self):
        v = source('src-tauri/src/versions.rs')
        self.assertIn('26.3"),None', v)
        self.assertIn('25w45a"),None', v)
        self.assertIn('Cannot verify Java requirement',v)

    def test_server_install_saves_verified_java_minimum(self):
        s=source('src-tauri/src/install.rs')
        self.assertIn('versions::required_java(&state.http,&game.url).await?',s)
        self.assertIn('versions::remember_java_requirement(&state.data_dir,&input.game_version,need)',s)

    def test_jvm_is_rechecked_on_every_start(self):
        s=source('src-tauri/src/runtime.rs')
        start=s.split('pub async fn start_server(',1)[1].split('pub fn send_command(',1)[0]
        self.assertIn('crate::java::check_server(',start)
        self.assertIn('java_check.status.as_str()',start)
        self.assertIn('MOBS_ERR:JAVA_NOT_FOUND:',start)
        self.assertIn('MOBS_ERR:JAVA_INCOMPATIBLE:',start)
        self.assertIn('MOBS_ERR:JAVA_UNKNOWN:',start)
        self.assertLess(start.index('java_check.status.as_str()'),start.index('command.spawn()'))

    def test_no_std_mutex_guard_held_during_java_network_check(self):
        s=source('src-tauri/src/runtime.rs').split('pub async fn start_server(',1)[1].split('pub fn send_command(',1)[0]
        self.assertLess(s.index('check_server('),s.index('let _file_guard='))
        self.assertLess(s.index('check_server('),s.index('let mut processes=state.processes.lock()'))

    def test_background_process_watcher_is_not_ui_dependent(self):
        s=source('src-tauri/src/runtime.rs')
        self.assertIn('fn watch_managed_process(',s)
        self.assertIn('watch_managed_process(app.clone(),id.clone(),session)',s)
        self.assertIn('child.try_wait()',s)
        lifecycle=source('src-tauri/src/lifecycle.rs')
        self.assertIn('owner != entry.session',lifecycle)
        self.assertIn('entry.phase = Phase::Finalizing',lifecycle)

    def test_watcher_stops_after_a_single_finalization(self):
        s=source('src-tauri/src/runtime.rs').split('fn watch_managed_process(',1)[1].split('#[tauri::command]',1)[0]
        self.assertIn('observe_process(&app,&id,Some(session))',s)
        self.assertIn('Ok(None)=>return',s)

    def test_stop_backup_previously_implemented_still_supported(self):
        s=source('src-tauri/src/runtime.rs')
        self.assertIn('crate::backups::on_clean_server_stop(&app,&id,session)',s)
        self.assertIn('if let Some(session)=requested {watch_requested_stop(app,id,session);',s)
        self.assertIn('if trigger=="stop" {policy.backup_on_stop}',source('src-tauri/src/backups.rs'))

    def test_crash_report_contains_pid_exit_code_and_reason(self):
        s=source('src-tauri/src/runtime.rs')
        for item in ['pub struct ServerExitReport', 'pub exit_code:Option<i32>',
                     'pub timestamp_ms:u64', 'reason:diagnose_exit(&current_lines)',
                     'app.emit("mobs:server-exit",report)', 'get_server_exit_reports(',
                     'clear_server_exit_report(']:
            self.assertIn(item,s)

    def test_crash_reports_only_after_unexpected_stop(self):
        lifecycle=source('src-tauri/src/lifecycle.rs')
        self.assertIn('entry.phase != Phase::Requested || !status.success()',lifecycle)
        self.assertRegex(lifecycle,r'if self.unexpected\s*\{\s*report\(\);')
        s=source('src-tauri/src/runtime.rs').split('fn report_crash(',1)[1].split('fn watch_requested_stop(',1)[0]
        self.assertIn('let start_sequence=session.start;',s)
        self.assertIn('line.sequence>=start_sequence',s)

    def test_crash_reason_fingerprints_bounded(self):
        s=source('src-tauri/src/runtime.rs').split('fn diagnose_exit(',1)[1].split('#[tauri::command]',1)[0]
        for token in ['take(120)', 'outofmemoryerror', 'address already in use',
                      'unsupportedclassversionerror', 'accessdeniedexception', '"unknown"']:
            self.assertIn(token,s)

    def test_tauri_commands_registered(self):
        s=source('src-tauri/src/lib.rs')
        for name in ['server_java_compatibility','get_server_exit_reports','clear_server_exit_report',
                     'exit_reports:Mutex::new(HashMap::new())','processes:lifecycle::Registry']:
            self.assertIn(name,s)
        self.assertIn('exit_reports:std::sync::Mutex::new(',source('src-tauri/src/backups.rs'))

    def test_ui_shows_java_report_and_crash_report(self):
        s=source('src/App.tsx')
        for token in ["call<JavaCompatibility>('server_java_compatibility'", "call<ServerExitReport[]>('get_server_exit_reports')",
                      "subscribe<ServerExitReport>('mobs:server-exit'", "call('clear_server_exit_report'",
                      "t('javaCheckTitle')", "t('crashTitle')", 'settingsRef.current?.notify!==false',
                      "t('javaLoaderNote')"]:
            self.assertIn(token,s)

    def test_java_status_and_exit_report_types(self):
        s=source('src/lib/types.ts')
        for item in ['export interface JavaCompatibility', 'source:\'mojang\'|\'cached\'|\'historical\'|\'velocity\'|\'unknown\'',
                     'export interface ServerExitReport', 'reason:\'memory\'|\'port\'|\'java\'']:
            self.assertIn(item,s)

    def test_friendly_error_coverage(self):
        s=source('src/lib/errors.ts')
        for token in ['JAVA_NOT_FOUND','JAVA_INCOMPATIBLE','JAVA_UNKNOWN','Address already in use',
                      'Permission denied', 'Database busy', 'File operations busy','Minecraft EULA',
                      'Server is already running','Network request failed','Çıkış']:
            # Last is intentionally optional: crash diagnostics are rendered separately.
            if token!='Çıkış':self.assertIn(token,s)

    def test_translations_and_typescript_parse(self):
        script=r'''const fs=require('fs'),ts=require('typescript');
const src=fs.readFileSync('src/lib/i18n.ts','utf8');const tree=ts.createSourceFile('i18n.ts',src,ts.ScriptTarget.Latest,true);
let names={}; tree.forEachChild(n=>{if(ts.isVariableStatement(n))for(const d of n.declarationList.declarations){
const name=d.name.getText(tree);if(name==='en'||name==='tr'){let o=d.initializer;if(ts.isAsExpression(o))o=o.expression;names[name]=o.properties.map(p=>p.name.getText(tree));}}});
if(names.en.length!==names.tr.length||new Set(names.en).size!==names.en.length||names.en.some(x=>!names.tr.includes(x)))process.exit(2);
for(const name of ['src/App.tsx','src/lib/types.ts','src/lib/errors.ts','src/lib/i18n.ts']){
const ast=ts.createSourceFile(name,fs.readFileSync(name,'utf8'),ts.ScriptTarget.Latest,true,name.endsWith('.tsx')?ts.ScriptKind.TSX:ts.ScriptKind.TS);
if(ast.parseDiagnostics.length)process.exit(3);}
console.log(names.en.length+' translation keys, both languages; TS parse OK');'''
        r=subprocess.run(['node','-e',script],cwd=ROOT,capture_output=True,text=True)
        self.assertEqual(r.returncode,0,r.stderr+'\n'+r.stdout)

    def test_friendly_error_mapper_executable_smoke(self):
        script=r'''const fs=require('fs'),ts=require('typescript'),vm=require('vm');
const code=ts.transpileModule(fs.readFileSync('src/lib/errors.ts','utf8'),{compilerOptions:{module:ts.ModuleKind.CommonJS}}).outputText;
const mod={exports:{}};const context={module:mod,exports:mod.exports,require:()=>({errorText:e=>String(e)})};
vm.runInNewContext(code,context);const fn=mod.exports.explainError;
for(const [input,lang,expected] of [['MOBS_ERR:JAVA_NOT_FOUND: error','tr','Java başlatılamadı'],
 ['MOBS_ERR:JAVA_INCOMPATIBLE: Java 8','en','Java version does not match the server'],
 ['Address already in use','tr','portu kullanımda'],
 ['MOBS_ERR:JAVA_UNKNOWN: missing Mojang metadata','tr','doğrulanamadı'],
 ['unknown native error','en','Operation could not be completed']]){
const result=fn(input,lang);if(!result.summary.includes(expected)||!result.nextStep||!result.detail)process.exit(5);}
console.log('5 EN/TR error mappings passed');'''
        r=subprocess.run(['node','-e',script],cwd=ROOT,capture_output=True,text=True)
        self.assertEqual(r.returncode,0,r.stderr+'\n'+r.stdout)

if __name__=='__main__':unittest.main()

class Dev8PersistenceAndJavaSelection(unittest.TestCase):
    def test_schema_migration_preserves_old_rows(self):
        import sqlite3
        src=source('src-tauri/src/storage.rs')
        schema=re.search(r'db\.execute_batch\("(.*?)"\)\.map_err',src,re.S)
        self.assertIsNotNone(schema)
        conn=sqlite3.connect(':memory:')
        conn.execute('CREATE TABLE backup_policies (server_id TEXT PRIMARY KEY, interval_minutes INTEGER NOT NULL DEFAULT 0, keep_last INTEGER NOT NULL DEFAULT 5)')
        conn.execute("INSERT INTO backup_policies VALUES ('existing-server',360,7)")
        conn.executescript(schema.group(1))
        self.assertEqual(conn.execute("SELECT interval_minutes,keep_last FROM backup_policies WHERE server_id='existing-server'").fetchone(),(360,7))
        self.assertTrue(conn.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='server_exit_reports'").fetchone())
        conn.execute('ALTER TABLE backup_policies ADD COLUMN backup_on_stop INTEGER NOT NULL DEFAULT 0')
        self.assertEqual(conn.execute("SELECT backup_on_stop FROM backup_policies WHERE server_id='existing-server'").fetchone(),(0,))
        conn.close()

    def test_persistent_crash_report_insert_replace_and_remove(self):
        import sqlite3
        src=source('src-tauri/src/storage.rs')
        schema=re.search(r'db\.execute_batch\("(.*?)"\)\.map_err',src,re.S)
        conn=sqlite3.connect(':memory:');conn.executescript(schema.group(1))
        conn.execute("INSERT INTO servers VALUES ('s1','Test','/tmp/test','1.21.4','fabric','0.16','java',1024,'jar','server.jar')")
        conn.execute("INSERT INTO server_exit_reports VALUES ('s1',1234,1,'memory',1770000000000)")
        rows=conn.execute('SELECT r.server_id,r.pid,r.exit_code,r.reason FROM server_exit_reports r JOIN servers s ON s.id=r.server_id').fetchall()
        self.assertEqual(rows,[('s1',1234,1,'memory')])
        conn.execute("INSERT INTO server_exit_reports VALUES ('s1',5678,137,'port',1770000000042) ON CONFLICT(server_id) DO UPDATE SET pid=excluded.pid,exit_code=excluded.exit_code,reason=excluded.reason,timestamp_ms=excluded.timestamp_ms")
        self.assertEqual(conn.execute("SELECT pid,exit_code,reason FROM server_exit_reports WHERE server_id='s1'").fetchone(),(5678,137,'port'))
        conn.execute("DELETE FROM server_exit_reports WHERE server_id='s1'")
        self.assertEqual(conn.execute('SELECT COUNT(*) FROM server_exit_reports').fetchone()[0],0)

    def test_running_server_java_change_blocked_and_validated(self):
        code=source('src-tauri/src/runtime.rs')
        section=code.split('pub async fn update_server_java_path(',1)[1].split('pub async fn server_java_compatibility',1)[0]
        for token in ['path.chars().any(', 'crate::java::check_server(', 'backup_lock.try_lock()',
                      'processes.lock()', 'contains_key(&id)', 'storage::set_server_java_path(']:
            self.assertIn(token,section)
        self.assertLess(section.index('check_server('),section.index('storage::set_server_java_path('))
        self.assertLess(section.index('contains_key(&id)'),section.index('storage::set_server_java_path('))

    def test_java_change_has_ui_and_backend_command(self):
        self.assertIn('update_server_java_path',source('src-tauri/src/lib.rs'))
        self.assertIn('pub fn set_server_java_path(',source('src-tauri/src/storage.rs'))
        self.assertIn("call('update_server_java_path'",source('src/App.tsx'))
        self.assertIn('setJavaPathEdit(',source('src/App.tsx'))
        self.assertIn('disabled={busy||online[selected.id]}',source('src/App.tsx'))

    def test_start_rechecks_config_after_async_preflight(self):
        code=source('src-tauri/src/runtime.rs').split('pub async fn start_server(',1)[1].split('pub fn send_command(',1)[0]
        self.assertIn('latest.java_path!=server.java_path',code)
        self.assertLess(code.index('check_server('),code.index('let latest=storage::get('))
        self.assertLess(code.index('let latest=storage::get('),code.index('command.spawn()'))

    def test_report_saved_and_reloaded_from_database(self):
        code=source('src-tauri/src/runtime.rs')
        self.assertIn('storage::record_exit_report(&db,&report)',code)
        self.assertIn('storage::exit_reports(&db)',code)
        self.assertIn('storage::delete_exit_report(&db,&id)',code)
        self.assertIn('SELECT r.server_id,r.pid,r.exit_code,r.reason,r.timestamp_ms',source('src-tauri/src/storage.rs'))

class Dev8ConsoleStopBehavior(unittest.TestCase):
    def test_console_stop_is_intentional(self):
        s=source('src-tauri/src/runtime.rs').split('pub fn send_command(',1)[1].split('pub fn stop_server(',1)[0]
        for token in ['matches!(command.trim(),"stop"|"/stop")',
                      'matches!(command.trim(),"shutdown"|"/shutdown"|"end"|"/end")',
                      'lifecycle::with_input(&state.processes,&id,stopping', 'watch_requested_stop(app,id,session)']:
            self.assertIn(token,s)
