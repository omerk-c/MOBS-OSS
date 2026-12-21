"""Static source checks for v0.4.0. Rust tests/desktop runs are separately required."""
import unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def source(p):return (ROOT/p).read_text(encoding='utf-8')
class V040Contracts(unittest.TestCase):
    def test_import_preserves_source_and_validates_launcher(self):
        code=source('src-tauri/src/import_server.rs')
        for token in ['inspect_folder','canonicalize','safe_relative','candidates.iter().any','storage::insert','file_type().map_err','is_symlink']:
            self.assertIn(token,code)
        self.assertNotIn('remove_dir_all',code.split('#[cfg(test)]')[0])
    def test_permanent_delete_explicit_double_confirm_and_stopped(self):
        code=source('src-tauri/src/runtime.rs')
        for token in ['delete_files.unwrap_or(false)','confirm_path.as_deref()','confirmation!=server.name',
                      'verify_permanent_target','mobs-deleting-','fs::rename(&real,&staged)','fs::remove_dir_all(&staged)','try_wait']:
            self.assertIn(token.replace(' ',''),code.replace(' ',''))
    def test_backups_are_local_verified_and_reversible_without_overwrite(self):
        code=source('src-tauri/src/backups.rs')
        for token in ['Sha256','sha256_file(&file)?!=record.sha256','create_new(&output)','manifest_ok','ZipArchive','ZipWriter','is_symlink',
                      'blocked_running','restore_backup','final_dir.exists()','fs::rename(&stage,&final_dir)','safe_zip_name']:
            self.assertIn(token,code)
        self.assertNotIn('googleapis',code)
        self.assertNotIn('dropbox.com',code)
    def test_scheduled_backups_only_while_app_running(self):
        code=source('src-tauri/src/backups.rs')
        for token in ['start_scheduler','Duration::from_secs(60)','due_backups','backup_impl','interval_minutes']:
            self.assertIn(token,code)
    def test_locks_guard_mutating_actions(self):
        for path in ['runtime.rs','properties.rs','mods.rs','modpacks.rs','import_server.rs']:
            self.assertIn('backup_lock',source('src-tauri/src/'+path),path)
    def test_schema_migration_and_command_registration(self):
        db=source('src-tauri/src/storage.rs');api=source('src-tauri/src/lib.rs')
        for table in ['CREATE TABLE IF NOT EXISTS backup_policies','CREATE TABLE IF NOT EXISTS backups']:
            self.assertIn(table,db)
        for command in ['import_existing_server','inspect_existing_server','create_backup','list_backups','restore_backup','set_backup_policy','get_backup_policy']:
            self.assertIn('::'+command,api)
    def test_frontend_wiring_and_translations(self):
        app=source('src/App.tsx');lang=source('src/lib/i18n.ts')
        en=lang.split('const en = {',1)[1].split('} as const;',1)[0]
        tr=lang.split('const tr: Record<TranslationKey,string> = {',1)[1].split('};',1)[0]
        for term in ['import_existing_server','inspect_existing_server','create_backup','restore_backup','set_backup_policy','deleteFiles','confirmPath']:
            self.assertIn(term,app)
        for key in ['backupNav','permanentDelete','backupInterval','importExisting','backupRestore','exactFolder']:
            self.assertIn(key+':',en)
            self.assertIn(key+':',tr)
if __name__=='__main__':unittest.main()
