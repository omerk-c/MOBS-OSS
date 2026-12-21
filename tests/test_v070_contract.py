"""Source-level checks for v0.7.0 Playit improvements and public status UI."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]

def read(relative: str) -> str:
    return (ROOT / relative).read_text(encoding='utf-8')

class V070Contracts(unittest.TestCase):
    def test_backend_commands_and_linux_controls(self):
        lib = read('src-tauri/src/lib.rs')
        playit = read('src-tauri/src/playit.rs')
        for command in ['playit_agent_logs', 'playit_public_status']:
            self.assertIn(f'playit::{command}', lib)
            self.assertIn(f'fn {command}', playit)
        for token in ['systemctl --user', 'journalctl', 'Action::Restart', 'status_command', 'restart_command', 'log_command']:
            self.assertIn(token, playit)
        self.assertNotIn('sh -c', playit)

    def test_frontend_wiring_and_types(self):
        app = read('src/App.tsx')
        types = read('src/lib/types.ts')
        for token in ["'playit_agent_logs'", "'playit_public_status'", 'loadPlayitLogs', 'loadPlayitPublicStatus', 'playitPublicStatus', 'playitLogs', "controlPlayit('restart')"]:
            self.assertIn(token, app)
        for token in ['export interface PlayitAgentLogTail', 'export interface PlayitPublicStatus', 'restart_command:string', 'icon_data_url:string|null']:
            self.assertIn(token, types)

    def test_translation_keys_exist_in_both_languages(self):
        text = read('src/lib/i18n.ts')
        for key in ['playitStatusLookup', 'playitFetchInfo', 'playitStatusPanel', 'playitStatusAction', 'playitLogs', 'playitControlMode', 'playitDetectedService', 'playitCliVersion']:
            self.assertEqual(text.count(key + ':'), 2, key)

if __name__ == '__main__':
    unittest.main()
