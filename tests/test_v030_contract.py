"""Static contracts supplement (but cannot replace) Rust/TS integration tests."""
import re
import unittest
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def source(path):return (ROOT/path).read_text(encoding="utf8")

class V030Contracts(unittest.TestCase):
    def test_archive_recovery_registered(self):
        lib=source("src-tauri/src/lib.rs")
        db=source("src-tauri/src/storage.rs")
        runtime=source("src-tauri/src/runtime.rs")
        for command in ("list_archived_servers", "restore_archived_server"):
            self.assertIn(f"runtime::{command}",lib)
            self.assertIn(f"fn {command}",runtime)
        self.assertIn("CREATE TABLE IF NOT EXISTS archived_servers",db)
        self.assertIn("unchecked_transaction",db)
        self.assertIn("folder rolled back",runtime)
        self.assertIn("Original server path is occupied",runtime)

    def test_configuration_does_not_silently_discard_original(self):
        props=source("src-tauri/src/properties.rs")
        self.assertIn("Cannot read existing server.properties",props)
        self.assertIn("Cannot back up server.properties",props)
        self.assertIn("properties.bak-",props)
        self.assertIn("original restored",props)

    def test_mod_security_and_opt_in(self):
        mods=source("src-tauri/src/mods.rs")
        pack=source("src-tauri/src/modpacks.rs")
        self.assertIn("fn matches_existing",mods)
        self.assertIn('"sha512"',mods)
        self.assertIn('already_installed',mods)
        self.assertIn("selected_optional",pack)
        self.assertIn('"optional"',pack)
        self.assertIn("Optional file selection is invalid",pack)
        self.assertIn("Archive size overflow",pack)
        self.assertIn("File appeared during import",pack)

    def test_frontend_wiring_and_translations(self):
        app=source("src/App.tsx")
        keys=source("src/lib/i18n.ts")
        for name in ("list_archived_servers", "restore_archived_server", "selectedOptional", "resetModFilters", "matchTargetVersion"):
            self.assertIn(name,app)
        for name in ("archivedServers", "restoreArchive", "packOptional", "resetFilters", "matchServer", "alreadyInstalled"):
            self.assertEqual(keys.count(name+":"),2)
        self.assertIn('language: "en"',source("src-tauri/src/model.rs"))

if __name__=="__main__":unittest.main()
