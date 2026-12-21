import json
from pathlib import Path
import re
import sqlite3
import tempfile
import tomllib
import unittest

ROOT=Path(__file__).resolve().parents[1]

def read(path):return (ROOT/path).read_text(encoding='utf-8')

class Rc7SignedInstaller(unittest.TestCase):
    def test_versions_match(self):
        self.assertEqual(json.loads(read('package.json'))['version'],'0.8.0-rc.8')
        self.assertEqual(json.loads(read('src-tauri/tauri.conf.json'))['version'],'0.8.0-rc.8')
        self.assertEqual(tomllib.loads(read('src-tauri/Cargo.toml'))['package']['version'],'0.8.0-rc.8')
        self.assertIn('v0.8.0-rc.8',read('src/splash.ts'))
    def test_real_tauri_updater_and_opt_in_artifacts(self):
        self.assertIn('tauri-plugin-updater',read('src-tauri/Cargo.toml'))
        self.assertNotIn('createUpdaterArtifacts',read('src-tauri/tauri.conf.json'))
        self.assertTrue(json.loads(read('src-tauri/updater-artifacts.conf.json'))['bundle']['createUpdaterArtifacts'])
    def test_backend_only_updater_capability_not_granted_to_webview(self):
        cap=json.loads(read('src-tauri/capabilities/default.json'))
        self.assertFalse(any('updater:' in str(x) for x in cap['permissions']))
        self.assertNotIn('@tauri-apps/plugin-updater',read('package.json'))
        self.assertIn('install_signed_update',read('src-tauri/src/lib.rs'))
    def test_no_unsigned_or_implicit_channel_installation(self):
        code=read('src-tauri/src/update_install.rs')
        for line in ('MOBS_UPDATE_PUBKEY','MOBS_UPDATE_REPO','UPDATE_CHANNEL != "public"','UPDATE_CHANNEL == "private"','trusted_public_key().is_none()'):
            self.assertIn(line,code)
        self.assertNotIn('dangerousInsecureTransportProtocol',read('src-tauri/tauri.conf.json'))
        self.assertNotIn('MOBS_UPDATE_PUBKEY',read('src-tauri/tauri.conf.json'))
        self.assertNotIn('TAURI_SIGNING_PRIVATE_KEY',read('src-tauri/src/update_install.rs'))
    def test_versions_repo_and_endpoint_are_strict(self):
        code=read('src-tauri/src/update_install.rs')
        for line in ('release_tag.as_deref() != Some(tag.as_str())','target <= current','target.to_string() != expected','latest.status != "available"','Version::parse','https://github.com/{owner}/{repo}/releases/download/{tag}/latest.json','Url::parse(&endpoint)'):
            self.assertIn(line,code)
    def test_install_blocks_live_servers_and_any_pending_stop(self):
        code=read('src-tauri/src/update_install.rs')
        for line in ('ensure_idle(&state)?','state.processes.lock()','if running != 0','state.update_install_lock.try_lock()','state.backup_lock.try_lock()'):
            self.assertIn(line,code)
    def test_backup_before_install_only_copies_own_data(self):
        code=read('src-tauri/src/update_install.rs')
        for line in ('snapshot_app_data(&state, &tag)?','update.install(bytes)'):
            self.assertIn(line,code)
        recovery=read('src-tauri/src/update_recovery.rs')
        for line in ('VACUUM main INTO ?1','update-safety-backups','settings.json','APPIMAGE','PRAGMA integrity_check'):
            self.assertIn(line,recovery)
        self.assertLess(code.find('snapshot_app_data(&state, &tag)?'),code.find('update.install(bytes)'))
        self.assertNotIn('world/',code)
    def test_vacuum_sqlite_in_wal_mode_is_valid(self):
        with tempfile.TemporaryDirectory() as directory:
            parent=Path(directory); source=sqlite3.connect(parent/'mobs.sqlite3')
            source.execute('PRAGMA journal_mode=WAL');source.execute('CREATE TABLE servers (name TEXT)');source.execute("INSERT INTO servers VALUES ('world1')");source.commit()
            source.execute('VACUUM main INTO ?', (str(parent/'snapshot.sqlite3'),))
            backup=sqlite3.connect(parent/'snapshot.sqlite3')
            self.assertEqual(backup.execute('PRAGMA integrity_check').fetchone()[0],'ok')
            self.assertEqual(backup.execute('SELECT name FROM servers').fetchone()[0],'world1')
            backup.close();source.close()
    def test_progress_and_ui_confirmation(self):
        app=read('src/App.tsx');install=read('src-tauri/src/update_install.rs')
        for s in ('installApproved','update_install_readiness','mobs:update-install-progress','install_signed_update','updateInstallWarning','updateInstallAgree'):
            self.assertIn(s,app)
        self.assertIn('mobs:update-install-progress',install)
    def test_splash_cannot_install_package(self):
        self.assertNotIn('install_signed_update',read('src/splash.ts'))
        self.assertNotIn('install_signed_update',read('src-tauri/src/update_feed.rs'))
    def test_appimage_guard_and_windows_scope(self):
        code=read('src-tauri/src/update_install.rs')
        self.assertIn('APPIMAGE',code)
        self.assertIn('debug_assertions',code)
        self.assertIn('target_os = "windows"',code)
    def test_snapshot_disables_key_before_compile_time_config(self):
        code=read('src-tauri/src/update_install.rs')
        self.assertIn('UPDATES_ENABLED: bool = false',read('src-tauri/src/update_feed.rs'))
        self.assertLess(code.index('if !update_feed::UPDATES_ENABLED'),code.index('option_env!("MOBS_UPDATE_PUBKEY")'))
        self.assertIn('assert!(trusted_public_key().is_none());',code)

if __name__=='__main__':unittest.main()
