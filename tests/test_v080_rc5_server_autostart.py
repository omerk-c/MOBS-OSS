"""Autostart source contracts. Rust unit tests exercise actual SQLite behavior when cargo is available."""
from pathlib import Path
import re
import unittest
ROOT=Path(__file__).resolve().parents[1]
def get(name): return (ROOT/name).read_text(encoding='utf8')
class ServerAutostartContracts(unittest.TestCase):
    def test_db_default_disabled_and_migration(self):
        s=get('src-tauri/src/storage.rs')
        self.assertIn('CREATE TABLE IF NOT EXISTS server_launch_preferences',s)
        self.assertIn('auto_start INTEGER NOT NULL DEFAULT 0',s)
        self.assertIn('Err(rusqlite::Error::QueryReturnedNoRows)=>Ok(false)',s)
    def test_server_specific_prefs(self):
        s=get('src-tauri/src/storage.rs')
        self.assertIn('ON CONFLICT(server_id) DO UPDATE SET auto_start=excluded.auto_start',s)
        self.assertIn('JOIN servers s ON s.id=p.server_id',s)
        self.assertIn('WHERE p.auto_start=1',s)
    def test_reject_unknown_server(self):
        s=get('src-tauri/src/storage.rs')
        self.assertIn('get(db,id)?; // Reject unknown',s)
        self.assertIn('pub fn set_server_autostart',s)
    def test_removal_prevents_surprise_restart(self):
        s=get('src-tauri/src/storage.rs')
        self.assertGreaterEqual(s.count('DELETE FROM server_launch_preferences WHERE server_id=?1'),2)
        for name in ['fn deleting_server_removes_its_preference','fn archived_server_restore_requires_new_opt_in']:
            self.assertIn(name,s)
    def test_rust_unit_tests(self):
        s=get('src-tauri/src/storage.rs')
        for name in ['fn default_off_and_per_server_selection','fn preferences_survive_database_reopening_and_legacy_migration', 'fn nonexistent_ids_cannot_enable_autostart']:
            self.assertIn(name,s)
    def test_launch_uses_existing_guarded_runtime(self):
        s=get('src-tauri/src/server_autostart.rs')
        self.assertIn('runtime::start_server(app.clone(),id.clone()).await',s)
        self.assertIn('runtime::publish_console',s)
        self.assertNotIn('Command::new',s)
        self.assertNotIn('while ',s)
    def test_single_start_hook(self):
        s=get('src-tauri/src/lib.rs')
        self.assertEqual(s.count('server_autostart::start_enabled_on_mobs_launch('),1)
        self.assertIn('server_autostart::get_server_autostart,server_autostart::set_server_autostart',s)
    def test_config_checkbox_and_saved_backend(self):
        s=get('src/App.tsx')
        for token in ['serverAutostartLabel','serverAutostartHelp',"'get_server_autostart'", "'set_server_autostart'", "serverId:selected.id,autoStart:enabled"]:
            self.assertIn(token,s)
        self.assertIn('disabled={busy||serverAutostartPolicy?.server_id!==selected.id}',s)
    def test_velocity_has_config_tab(self):
        s=get('src/App.tsx')
        self.assertIn("{id:'proxy',key:'velocityBackendsTitle',icon:Settings2},{id:'config',key:'config',icon:Settings2}",s)
    def test_login_requires_mobs_autostart(self):
        s=get('src/lib/i18n.ts')
        self.assertIn('MOBS uygulaması da sistemin Otomatik Başlat listesinde olmalıdır',s)
        self.assertIn('also enable MOBS in your system autostart',s)
    def test_no_private_modes_in_official(self):
        s=get('src-tauri/src/properties.rs')
        if not (ROOT/'PRIVATE_LOCAL_TEST.md').exists():
            self.assertIn('Identity verification must remain on in the current release',s)
