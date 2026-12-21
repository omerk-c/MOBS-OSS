"""Regression assertions for the three compile failures in MOBS v0.7.0.

Source checks supplement (do not replace) real TypeScript and Cargo builds.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]

class CompileHotfixContracts(unittest.TestCase):
    def test_no_unused_menu_index(self):
        app = (ROOT / 'src/App.tsx').read_text(encoding='utf-8')
        self.assertIn('MENU.map(({page:dest,key,icon:Icon})=><button', app)
        self.assertNotIn('MENU.map(({page:dest,key,icon:Icon},i)', app)

    def test_playit_fallback_does_not_move_executable_before_formats(self):
        code = (ROOT / 'src-tauri/src/playit.rs').read_text(encoding='utf-8')
        fallback = code.split('Ok(ExecTarget {', -1)[-1].split('})', 1)[0]
        self.assertIn('executable: executable.clone(),', fallback)
        self.assertIn('format!("{} status", executable)', fallback)
        self.assertIn('format!("{} restart", executable)', fallback)

    def test_every_appstate_initializer_has_playit_control(self):
        for rel in ['src-tauri/src/lib.rs','src-tauri/src/backups.rs']:
            data = (ROOT / rel).read_text(encoding='utf-8')
            inits = re.findall(r'(?<!struct )AppState\s*\{[^}]*\}', data, re.DOTALL)
            self.assertTrue(inits, rel)
            for initializer in inits:
                self.assertIn('playit_control:', initializer, rel)

if __name__ == '__main__':
    unittest.main()
