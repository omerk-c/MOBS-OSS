"""dev.5 source/SQLite contracts; real Rust builds and Linux/Windows integration must still be run."""
from pathlib import Path
import json
import re
import sqlite3
import unittest

ROOT=Path(__file__).resolve().parents[1]
def read(path):return (ROOT/path).read_text(encoding='utf-8')

class Dev5Contracts(unittest.TestCase):
    def test_versions(self):
        for path in ['package.json','src-tauri/tauri.conf.json']:
            self.assertEqual(json.loads(read(path))['version'],'0.8.0-rc.8')
        self.assertIn('version = "0.8.0-rc.8"',read('src-tauri/Cargo.toml'))
        self.assertIn('MOBS v0.8.0-rc.8',read('src/App.tsx'))

    def test_sqlite_schema_is_additive_and_disabled_by_default(self):
        source=read('src-tauri/src/storage.rs')
        ddl=re.search(r'db\.execute_batch\("(.*?)"\)\.map_err',source,re.S).group(1)
        db=sqlite3.connect(':memory:')
        db.executescript(ddl)
        self.assertEqual({r[1] for r in db.execute('pragma table_info(playit_automation)')}, {'server_id','auto_start','auto_stop'})
        db.execute("insert into playit_automation (server_id) values ('abc')")
        self.assertEqual(db.execute("select auto_start,auto_stop from playit_automation where server_id='abc'").fetchone(),(0,0))
        db.executescript(ddl)  # migration is repeatable

    def test_playit_commands_registered_in_backend_and_ui(self):
        code=read('src-tauri/src/lib.rs');ui=read('src/App.tsx')
        for name in ['playit_auto_policy','playit_set_auto_policy','playit_auto_report']:
            self.assertIn('playit::'+name,code)
            self.assertIn("'"+name+"'",ui)
        self.assertIn('playit_auto_owned:Mutex<bool>',code)
        self.assertIn('playit_auto_owner_pid:Mutex<Option<u32>>',code)
        test_appstate=read('src-tauri/src/backups.rs')
        self.assertIn('playit_auto_owner_pid:std::sync::Mutex::new(None)',test_appstate)

    def test_automation_opt_in_and_safety_guards(self):
        code=read('src-tauri/src/playit.rs')
        for token in ['if auto_stop && !auto_start','if (auto_start||auto_stop) && !confirmed',
                      'cfg!(target_os="linux")','supports_automatic_service(&target)',
                      'managed_server_running(&state,&id,session)','other_managed_server_running(&state)',
                      'playit_auto_owned.lock()', 'service_main_pid(&target)', 'current!=expected',
                      'release_auto_ownership(&state)', 'read_link(&state,id.clone())',
                      'link.online_mode!=Some(true)','link.local_port.is_none()']:
            self.assertIn(token,code,token)
        self.assertNotIn('Command::new("sh")',code)
        self.assertIn('if !policy.auto_start {return;}',code)
        self.assertIn('if !policy.auto_stop {return;}',code)

    def test_runtime_hooks_after_start_and_observed_exit(self):
        code=read('src-tauri/src/runtime.rs')
        self.assertIn('tauri::async_runtime::spawn(crate::playit::on_server_started',code)
        self.assertIn('tauri::async_runtime::spawn(crate::playit::on_server_exited',code)
        self.assertLess(code.index('drop(processes);'),code.index('on_server_started(app.clone(),id,session)'))
        self.assertLess(code.index('processes.insert(id.clone(),child)'),code.index('on_server_started(app.clone(),id,session)'))

    def test_systemd_only_and_symlink_path_support(self):
        code=read('src-tauri/src/playit.rs')
        self.assertIn('"systemd-user"|"systemd-system"',code)
        self.assertIn('let canonical=path.canonicalize()',code)
        self.assertIn('canonical.file_name()',code)
        self.assertNotIn('|| path.is_symlink()',code)
        self.assertIn('let (success,message)=run_control(&target,Action::Start)',code)
        self.assertIn('let (success,message)=run_control(&target,Action::Stop)',code)

    def test_filename_search_stays_inside_server_and_is_bounded(self):
        code=read('src-tauri/src/file_manager.rs')
        for token in ['MAX_SEARCH_RESULTS: usize = 150','MAX_SEARCH_SCANNED: usize = 12000',
                      'MAX_SEARCH_DEPTH: usize = 8','fn search_names(', 'VecDeque',
                      'fs::symlink_metadata(&path)','meta.file_type().is_symlink()',
                      'relative_components(&relative,false)','name.starts_with(".mobs-")',
                      'pub fn search_server_files(','server_root(&state,&server_id)']:
            self.assertIn(token,code,token)
        self.assertIn('file_manager::search_server_files',read('src-tauri/src/lib.rs'))

    def test_frontend_filename_search_and_text_find(self):
        app=read('src/App.tsx')
        for token in ["call<ServerFileSearchResults>('search_server_files'", 'filenameQuery',
                      'setFilenameQuery','nameResults?.truncated', 'findInput', 'findOpen',
                      'editor.current?.setSelectionRange','event.ctrlKey||event.metaKey',
                      "event.key.toLowerCase()==='f'", 'navigateMatch(e.shiftKey?-1:1)',
                      'setFindQuery', 'new RegExp(escaped', 'matches.length']:
            self.assertIn(token,app,token)
        self.assertIn('export interface ServerFileSearchResults',read('src/lib/types.ts'))

    def test_bilingual_key_parity(self):
        i18n=read('src/lib/i18n.ts')
        left=i18n.split('const en = {',1)[1].split('} as const;',1)[0]
        right=i18n.split('const tr: Record<TranslationKey,string> = {',1)[1].split('\n};',1)[0]
        keys=lambda text:set(re.findall(r'(?m)(?:^|,)\s*([A-Za-z]\w*)\s*:',text))
        self.assertEqual(keys(left),keys(right))
        for name in ['filesSearchName','filesSearchLimit','filesFind','filesFindNext','filesFindPrev',
                     'playitAutoTitle','playitAutoStart','playitAutoStop','playitAutoSafety']:
            self.assertIn(name,keys(left))

    def test_doc_describes_limitations(self):
        notes=read('PATCH_NOTES_0.8.0-dev.5.md')
        for phrase in ['Windows','systemd','MainPID','Ctrl+F','12,000','not automatically']:
            self.assertIn(phrase,notes)

if __name__=='__main__':unittest.main()
