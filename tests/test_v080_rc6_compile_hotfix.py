import unittest
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]

class CompileHotfixTests(unittest.TestCase):
    def read(self,p):return (ROOT/p).read_text(encoding='utf8')

    def test_async_tauri_command_returns_result(self):
        code=self.read('src-tauri/src/lib.rs')
        self.assertIn("async fn check_for_updates(state:State<'_,AppState>)->Result<update_feed::UpdateCheck,String>{",code)
        self.assertIn('    Ok(report)\n}',code)
        self.assertNotIn("async fn check_for_updates(state:State<'_,AppState>)->update_feed::UpdateCheck{",code)

    def test_backup_fixture_supplies_new_appstate_field(self):
        code=self.read('src-tauri/src/backups.rs')
        self.assertIn('last_update_check:std::sync::Mutex::new(None)',code)
        self.assertIn('http:crate::versions::client().unwrap()',code)

    def test_channel_still_isolated(self):
        code=self.read('src-tauri/src/update_feed.rs')
        private=(ROOT/'PRIVATE_LOCAL_TEST.md').exists()
        self.assertIn('UPDATE_CHANNEL: &str = "'+('private' if private else 'public')+'"',code)
        self.assertIn('if UPDATE_CHANNEL == "private"',code)

if __name__=='__main__':unittest.main()
