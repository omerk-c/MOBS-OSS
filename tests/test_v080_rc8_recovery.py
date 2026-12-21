"""rc.8 recovery regression contracts; no live Minecraft worlds are required."""
import json
from pathlib import Path
import sqlite3
import tempfile
import tomllib
import unittest

ROOT=Path(__file__).resolve().parents[1]
def read(name): return (ROOT/name).read_text(encoding='utf-8')

class RecoveryCenterContracts(unittest.TestCase):
    def test_version_bump_matches(self):
        self.assertEqual(json.loads(read('package.json'))['version'],'0.8.0-rc.9')
        self.assertEqual(json.loads(read('src-tauri/tauri.conf.json'))['version'],'0.8.0-rc.9')
        self.assertEqual(tomllib.loads(read('src-tauri/Cargo.toml'))['package']['version'],'0.8.0-rc.9')
        self.assertIn('v0.8.0-rc.9',read('src/splash.ts'))

    def test_rust_backups_test_initializer_includes_new_lock(self):
        self.assertIn('update_install_lock:tokio::sync::Mutex::new(())',read('src-tauri/src/backups.rs'))

    def test_no_unreachable_restart_return_on_linux(self):
        code=read('src-tauri/src/update_install.rs')
        self.assertIn('{ app.restart() }',code)
        self.assertIn('{ Ok(()) }',code)
        self.assertNotIn('app.restart();\n    Ok(())',code)

    def test_recovery_created_before_app_installation(self):
        code=read('src-tauri/src/update_install.rs')
        self.assertLess(code.index('snapshot_app_data(&state, &tag)?'), code.index('update.install(bytes)'))
        self.assertIn('update_recovery::snapshot_before_update',code)

    def test_sqlite_integrity_checks_and_file_hash(self):
        recovery=read('src-tauri/src/update_recovery.rs')
        for statement in ('VACUUM main INTO ?1','PRAGMA integrity_check','match_hash(dir, DB_NAME','match_hash(dir, SETTINGS_NAME','match_hash(dir, APPIMAGE_NAME','sha256_file(&archive)?'):
            self.assertIn(statement,recovery)

    def test_atomic_manifest_secure_backup_directory(self):
        code=read('src-tauri/src/update_recovery.rs')
        for statement in ('fs::rename(&staging, dir.join(MANIFEST_NAME))','sync_all()','PermissionsExt','0o700','symlink_metadata','before-', 'manual-'):
            self.assertIn(statement,code)

    def test_previous_appimage_is_mandatory_for_signed_update(self):
        code=read('src-tauri/src/update_recovery.rs')
        self.assertIn('if require_appimage { Some({',code)
        self.assertIn('APPIMAGE',code)
        self.assertIn('AppImage backup verification failed',code)
        self.assertIn('Cannot preserve previous AppImage',code)

    def test_manual_snapshots_work_without_signed_updates(self):
        code=read('src-tauri/src/update_recovery.rs')
        self.assertIn('create_manual_recovery_point',code)
        self.assertIn('create_snapshot(&state, env!("CARGO_PKG_VERSION"), false)?;',code)
        self.assertIn('state.backup_lock.try_lock()',code)
        self.assertIn('create_manual_recovery_point',read('src-tauri/src/lib.rs'))
        self.assertIn('create_manual_recovery_point',read('src/App.tsx'))

    def test_restore_not_attempted_in_running_app(self):
        code=read('src-tauri/src/update_recovery.rs')
        self.assertNotIn('fs::copy(&dir.join(DB_NAME)',code)
        self.assertIn('list_update_recovery_points',code)
        self.assertIn('open_update_recovery_folder',code)
        self.assertIn('Close MOBS',read('docs/UPDATE_RECOVERY_RC8.md')) if False else self.assertIn('MOBS processes',read('docs/UPDATE_RECOVERY_RC8.md'))

    def test_private_update_channel_safeguard_preserved(self):
        channel='private' if (ROOT/'PRIVATE_LOCAL_TEST.md').exists() else 'public'
        self.assertIn('UPDATE_CHANNEL: &str = "'+channel+'"',read('src-tauri/src/update_feed.rs'))
        self.assertIn('UPDATE_CHANNEL != "public"',read('src-tauri/src/update_install.rs'))
        self.assertNotIn('TAURI_SIGNING_PRIVATE_KEY',read('src-tauri/src/update_install.rs'))

    def test_full_source_ui_includes_recovery_functions(self):
        app=read('src/App.tsx');i18n=read('src/lib/i18n.ts')
        for name in ('recoveryPoints.map','createRecoveryPoint','refreshRecoveryPoints','openRecoveryFolder','recoveryAppImage'):
            self.assertIn(name,app)
        for lang in ("recoveryCreate:'Create metadata checkpoint'", "recoveryCreate:'Veri yedeği oluştur'"):
            self.assertIn(lang,i18n)

    def test_sqlite_wal_snapshot_integrity(self):
        with tempfile.TemporaryDirectory() as tmp:
            original=sqlite3.connect(Path(tmp)/'live.db')
            original.execute('PRAGMA journal_mode=WAL')
            original.execute('CREATE TABLE important_data (world TEXT)')
            original.execute('INSERT INTO important_data VALUES (?)',('protected',))
            original.commit()
            original.execute('VACUUM main INTO ?1',(str(Path(tmp)/'snapshot.db'),))
            original.close()
            check=sqlite3.connect(Path(tmp)/'snapshot.db')
            self.assertEqual(check.execute('PRAGMA integrity_check').fetchone()[0],'ok')
            self.assertEqual(check.execute('SELECT world FROM important_data').fetchone()[0],'protected')
            check.close()

if __name__=='__main__': unittest.main()
