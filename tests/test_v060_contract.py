"""Checks v0.6.0 wiring without pretending to run Rust or a live network tunnel."""
from pathlib import Path
import json
import re
import sqlite3
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[1]

class PlayitContractTest(unittest.TestCase):
    def test_registered_commands_and_lock(self):
        lib=(ROOT/'src-tauri/src/lib.rs').read_text(encoding='utf-8')
        for command in ['playit_server_link','playit_save_address','playit_agent_status','playit_agent_control']:
            self.assertIn(f'playit::{command}',lib)
        self.assertIn('playit_control:tokio::sync::Mutex',lib)

    def test_existing_settings_serde_default(self):
        model=(ROOT/'src-tauri/src/model.rs').read_text(encoding='utf-8')
        self.assertIn('#[serde(default)]',model)
        self.assertIn('playit_executable: "playit".into()',model)
        self.assertIn('playit_executable:string', (ROOT/'src/lib/types.ts').read_text(encoding='utf-8'))

    def test_storage_additive_migration(self):
        schema=(ROOT/'src-tauri/src/storage.rs').read_text(encoding='utf-8')
        self.assertIn('CREATE TABLE IF NOT EXISTS playit_server_links',schema)
        with sqlite3.connect(':memory:') as db:
            db.execute('CREATE TABLE servers (id TEXT PRIMARY KEY, name TEXT)')
            db.execute('INSERT INTO servers VALUES (?,?)',('legacy','Original'))
            db.execute('CREATE TABLE IF NOT EXISTS playit_server_links (server_id TEXT PRIMARY KEY, public_address TEXT NOT NULL DEFAULT \'\')')
            db.execute('INSERT INTO playit_server_links VALUES (?,?)',('legacy','example.playit.gg:25565'))
            self.assertEqual(db.execute('SELECT name FROM servers').fetchone()[0],'Original')
            self.assertEqual(db.execute('SELECT public_address FROM playit_server_links').fetchone()[0],'example.playit.gg:25565')

    def test_no_agent_distribution_or_secret_storage(self):
        rust=(ROOT/'src-tauri/src/playit.rs').read_text(encoding='utf-8')
        self.assertIn('"status"',rust)
        self.assertIn('"start"',rust)
        self.assertIn('"stop"',rust)
        self.assertIn('kill_on_drop(true)',rust)
        self.assertIn('Duration::from_secs(12)',rust)
        self.assertIn('let link=read_link(&state,server_id)?;',rust)
        self.assertIn('link.online_mode!=Some(true)',rust)
        self.assertNotIn('std::process::Command::new("sh")',rust)
        self.assertNotIn('cmd.arg("-c")',rust)
        self.assertNotIn('SECRET_KEY',rust)
        self.assertNotIn('Authorization',rust)
        self.assertFalse(list(ROOT.glob('**/playit*.exe')))

    def test_ui_and_translations_and_links(self):
        app=(ROOT/'src/App.tsx').read_text(encoding='utf-8')
        for token in ["page==='playit'", "'playit_save_address'", "'playit_agent_status'", "'playit_agent_control'", "playitAck", "playitLink.online_mode!==true"]:
            self.assertIn(token,app)
        langs=(ROOT/'src/lib/i18n.ts').read_text(encoding='utf-8')
        self.assertEqual(langs.count('playitNav:'),2)
        self.assertEqual(langs.count('playitGlobalWarning:'),2)
        cap=json.loads((ROOT/'src-tauri/capabilities/default.json').read_text(encoding='utf-8'))
        allowed=cap['permissions'][2]['allow']
        self.assertTrue(any(v.get('url')=='https://playit.gg/terms' for v in allowed))
        self.assertTrue(any(v.get('url')=='https://playit.gg/download' for v in allowed))

if __name__=='__main__':
    unittest.main()
