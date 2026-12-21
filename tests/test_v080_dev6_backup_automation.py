"""v0.8.0-rc.8 regression contracts plus real SQLite query checks.

Does not substitute for compiling Rust or testing a running Minecraft server.
"""
import json
import re
import sqlite3
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def code(path):
    return (ROOT / path).read_text(encoding='utf-8')


class Dev6BackupContracts(unittest.TestCase):
    def test_version_and_commands(self):
        self.assertEqual(json.loads(code('package.json'))['version'], '0.8.0-rc.9')
        self.assertEqual(json.loads(code('src-tauri/tauri.conf.json'))['version'], '0.8.0-rc.9')
        self.assertIn('version = "0.8.0-rc.9"', code('src-tauri/Cargo.toml'))
        self.assertIn('MOBS v0.8.0-rc.9', code('src/App.tsx'))
        for command in ['get_backup_status', 'delete_backup', 'create_backup', 'restore_backup', 'set_backup_policy']:
            self.assertIn('backups::'+command, code('src-tauri/src/lib.rs'))
            self.assertIn("'"+command+"'", code('src/App.tsx'))

    def test_schema_old_policies_default_to_opt_out(self):
        src=code('src-tauri/src/storage.rs')
        ddl = re.search(r'db\.execute_batch\("(.*?)"\)\.map_err',src,re.S).group(1)
        db=sqlite3.connect(':memory:')
        # A legacy 0.8.0-dev.5 database already has the old policy table.
        db.execute('CREATE TABLE backup_policies (server_id TEXT PRIMARY KEY, interval_minutes INTEGER NOT NULL DEFAULT 0, keep_last INTEGER NOT NULL DEFAULT 5)')
        db.execute("INSERT INTO backup_policies VALUES ('myserver',60,4)")
        db.executescript(ddl)
        self.assertIn('backup_run_status',set(r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")))
        self.assertIn('ALTER TABLE backup_policies ADD COLUMN backup_on_stop',src)
        db.execute('ALTER TABLE backup_policies ADD COLUMN backup_on_stop INTEGER NOT NULL DEFAULT 0')
        self.assertEqual(db.execute("SELECT interval_minutes,keep_last,backup_on_stop FROM backup_policies WHERE server_id='myserver'").fetchone(),(60,4,0))
        self.assertEqual(db.execute('SELECT count(*) FROM backup_run_status').fetchone(),(0,))

    def test_due_schedule_is_throttled_by_attempts_and_policy_anchor(self):
        src=code('src-tauri/src/storage.rs')
        ddl=re.search(r'db\.execute_batch\("(.*?)"\)\.map_err',src,re.S).group(1)
        query=re.search(r'pub fn due_backups\(.*?db\.prepare\("(SELECT .*?)"\)\.map_err',src,re.S).group(1)
        note=re.search(r'pub fn note_backup_run\(.*?db\.execute\("(INSERT INTO backup_run_status.*?)",\s*params!',src,re.S).group(1)
        db=sqlite3.connect(':memory:')
        db.executescript(ddl)
        db.execute('INSERT INTO servers VALUES (?,?,?,?,?,?,?,?,?,?)',('s','Sample','/tmp/server','1.21','fabric','0.16','java',2048,'jar','server.jar'))
        db.execute('INSERT INTO backup_policies(server_id,interval_minutes,keep_last) VALUES (?,?,?)',('s',15,3))
        db.execute('INSERT INTO backup_run_status(server_id,schedule_anchor_at) VALUES (?,?)',('s',10000))
        self.assertEqual(db.execute(query,(10800,)).fetchall(),[])
        self.assertEqual(db.execute(query,(10901,)).fetchall(),[('s',)])
        db.execute(note,('s',10901,'skipped_running','interval','Server running'))
        self.assertEqual(db.execute(query,(11000,)).fetchall(),[])
        self.assertEqual(db.execute(query,(11802,)).fetchall(),[('s',)])
        db.execute(note,('s',11802,'success','stop',None))
        self.assertEqual(db.execute('SELECT last_success_at,last_result,last_trigger,last_error FROM backup_run_status WHERE server_id=?',('s',)).fetchone(),(11802,'success','stop',None))
        self.assertEqual(db.execute(query,(11810,)).fetchall(),[])

    def test_clean_stop_requires_matching_pid_success_and_app_command(self):
        runtime=code('src-tauri/src/runtime.rs')
        backups=code('src-tauri/src/backups.rs')
        lifecycle=code('src-tauri/src/lifecycle.rs')
        for token in ['Phase::Requested', 'p.session == session', 'entry.phase != Phase::Requested || !status.success()',
                      'Server stop/automatic backup is still pending', 'owner == Some(self.session)']:
            self.assertIn(token,lifecycle)
        for token in ['fn watch_requested_stop(', 'fn finalize_server_exit(', 'watch_requested_stop(app,id,session)',
                      'on_clean_server_stop(&app,&id,session)']:
            self.assertIn(token,runtime)
        self.assertIn('run_automatic_backup(app,server_id,"stop",Some(session))',backups)
        self.assertIn('entry.allows_backup(owner)',backups)

    def test_backup_never_copies_running_files_and_restores_as_new_server(self):
        backups=code('src-tauri/src/backups.rs')
        for token in ['blocked_running(state,server_id,owner)?', 'sha256_file(&file)?!=record.sha256',
                      'if final_dir.exists()', 'fs::rename(&stage,&final_dir)',
                      'new_server=Server{id:Uuid::new_v4()', 'owned_backup_path(&state,&record)?',
                      'fs::remove_file(&path)']:
            self.assertIn(token,backups)
        self.assertIn('if ![0,15,30,60,360,720,1440].contains(&interval_minutes)',backups)
        self.assertIn('if mirror.auto_export',backups)

    def test_bilingual_ui_and_status_notifications(self):
        lang=code('src/lib/i18n.ts')
        en=lang.split('const en = {',1)[1].split('} as const;',1)[0]
        tr=lang.split('const tr: Record<TranslationKey,string> = {',1)[1].split('};',1)[0]
        for key in ['backup15m','backup30m','backupOnStop','backupLastError','backupNextDue','backupShowAll','backupDelete','backupTriggerStop','backupResultRunning']:
            self.assertIn(key+':',en)
            self.assertIn(key+':',tr)
        app=code('src/App.tsx')
        for token in ['backup_on_stop:e.target.checked', 'backupOnStop:backupPolicy.backup_on_stop',
                      "subscribe<BackupStatus>('mobs:backup-status'", 'visibleBackups.map(record=>',
                      'deleteStoredBackup(record)', "call<BackupStatus>('get_backup_status'"]:
            self.assertIn(token,app)

    def test_mc_status_direct_protocol_refactor_reserved_for_rc1(self):
        notes=code('PATCH_NOTES_0.8.0-dev.6.md')
        self.assertIn('rc.1',notes)
        self.assertIn('mcsrvstat.us',notes)
        self.assertIn('Minecraft Java',notes)

if __name__=='__main__':unittest.main()
