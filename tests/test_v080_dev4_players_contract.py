"""Player management integration/source contracts. Rust cargo tests and real server QA are still required."""
from pathlib import Path
import re, json, unittest
ROOT=Path(__file__).resolve().parents[1]
def source(path):return (ROOT/path).read_text(encoding='utf-8')

class Dev4PlayersContracts(unittest.TestCase):
    def test_version_bump(self):
        for file in ['package.json','src-tauri/tauri.conf.json']:
            self.assertEqual(json.loads(source(file))['version'],'0.8.0-rc.8')
        self.assertIn('version = "0.8.0-rc.8"',source('src-tauri/Cargo.toml'))

    def test_backend_registration_and_initialized_state(self):
        lib=source('src-tauri/src/lib.rs')
        self.assertIn('mod players;',lib)
        for command in ['get_player_overview','request_player_list','manage_player']:
            self.assertIn('players::'+command,lib)
            self.assertIn("'"+command+"'",source('src/App.tsx'))
        self.assertIn('player_tracking:Mutex<HashMap<String,players::PlayerTracker>>',lib)
        self.assertIn('player_tracking:Mutex::new(HashMap::new())',lib)
        self.assertIn('player_tracking:std::sync::Mutex::new',source('src-tauri/src/backups.rs'))

    def test_console_snapshots_come_from_managed_process(self):
        players=source('src-tauri/src/players.rs')
        runtime=source('src-tauri/src/runtime.rs')
        for item in ['tracker.session != Some(session)','tracker.request_at_ms','snapshot.updated_at_ms',
                     'PLAYER_LIST_TIMEOUT_MS','REQUEST_COOLDOWN_MS','child.session',
                     'child.try_wait()', 'stdin.write_all(b"list\\n")',
                     'parse_list_response(line, now_ms())','names.len() != count as usize']:
            self.assertIn(item,players,item)
        self.assertIn('crate::players::observe_server_output(&app,&id,session,&text)',runtime)
        self.assertIn('crate::players::reset_player_tracking',runtime)

    def test_actions_are_whitelisted_and_validate_usernames(self):
        rust=source('src-tauri/src/players.rs')
        self.assertIn('fn valid_username',rust)
        self.assertIn('is_ascii_alphanumeric()',rust)
        self.assertIn('PlayerAction::WhitelistAdd',rust)
        self.assertIn('PlayerAction::WhitelistRemove',rust)
        self.assertIn('PlayerAction::OpGrant',rust)
        self.assertIn('PlayerAction::OpRevoke',rust)
        self.assertIn('PlayerAction::Kick',rust)
        self.assertIn('if !confirmed',rust)
        self.assertNotIn('Command::new(',rust)
        self.assertNotIn('fs::write(',rust.split('#[cfg(test)]')[0])

    def test_player_files_are_bounded_readonly_and_symlink_safe(self):
        rust=source('src-tauri/src/players.rs')
        for required in ['MAX_PLAYER_JSON_BYTES','fs::symlink_metadata','file_type().is_symlink()',
                         'serde_json::from_slice','whitelist.json','ops.json','white-list']:
            self.assertIn(required,rust)
        self.assertIn('if metadata.len() > MAX_PLAYER_JSON_BYTES',rust)

    def test_ui_tab_and_l10n(self):
        app=source('src/App.tsx')
        self.assertIn("{id:'players',key:'playersTab',icon:Users}",app)
        self.assertIn("serverTab==='players'",app)
        for cmd in ['whitelist_add','whitelist_remove','op_grant','op_revoke','kick','whitelist_enable','whitelist_disable']:
            self.assertIn("act('"+cmd+"')",app)
        self.assertIn('window.confirm',app)
        self.assertIn('!validName',app)
        i18n=source('src/lib/i18n.ts')
        for key in ['playersTab','playersTitle','playersOnline','playersWhitelist','playersOperators',
                    'playersOpConfirm','playersWhitelistOffConfirm','playersListUnknown','playersCommandSent']:
            self.assertEqual(len(re.findall(r'\b'+key+r':',i18n)),2,key)
        types=source('src/lib/types.ts')
        self.assertEqual(types.count('export interface ServerFileEntry'),1)

if __name__=='__main__':unittest.main()
