"""Regression guards for the three Rust errors from the RC1 and dev.8 build logs.

These are source-shape tests, NOT a replacement for `cargo check` or `cargo test`.
"""
import re
import unittest
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def code(path): return (ROOT/path).read_text(encoding='utf-8')

class RC1CompileHotfix(unittest.TestCase):
    def test_process_watcher_receives_process_pid(self):
        s=code('src-tauri/src/runtime.rs')
        self.assertRegex(s,r'fn\s+watch_managed_process\(app:AppHandle,id:String,session:Session\)')
        self.assertEqual(len(re.findall(r'watch_managed_process\(app\.clone\(\),id\.clone\(\),session\)',s)),1)
        self.assertIn('let session=Session{pid,start:state.console_sequence.fetch_add(',s)
        self.assertNotIn('watch_managed_process(app.clone(),id.clone());',s)

    def test_watcher_called_only_after_process_is_registered_and_lock_released(self):
        s=code('src-tauri/src/runtime.rs')
        start=s.split('pub async fn start_server(',1)[1].split('pub fn send_command(',1)[0]
        self.assertLess(start.index('let pid=child.id();'),start.index('processes.insert(id.clone(),child);'))
        self.assertLess(start.index('processes.insert(id.clone(),child);'),start.index('drop(processes);'))
        self.assertLess(start.index('drop(processes);'),start.index('watch_managed_process(app.clone(),id.clone(),session);'))

    def test_varint_returns_buffer_not_unit(self):
        s=code('src-tauri/src/minecraft_ping.rs')
        body=s.split('fn varint(mut n: u32) -> Vec<u8> {',1)[1].split('fn decode_varint',1)[0]
        self.assertRegex(body,r'if n == 0 \{ break; \}\s*\}\s*result\s*\}')
        self.assertIn('assert_eq!(varint(300),vec![0xac,0x02])',s)

    def test_unicode_fixture_is_utf8_bytes_without_invalid_raw_byte_literal(self):
        s=code('src-tauri/src/minecraft_ping.rs')
        section=s.split('fn status_json_is_bounded(){',1)[1].split('fn no_guessing_unavailable_fields()',1)[0]
        self.assertIn('§a!',section)
        self.assertRegex(section,r'let v=r#".*§a!.*"#\.as_bytes\(\);')
        self.assertIn('data.extend_from_slice(v);',section)
        self.assertNotRegex(section,r'let v=br#')

    def test_version_stays_rc1_and_publishing_remains_manual(self):
        self.assertIn('"version": "0.8.0-rc.9"',code('package.json'))
        self.assertIn('"version": "0.8.0-rc.9"',code('src-tauri/tauri.conf.json'))
        self.assertIn('not published',code('PATCH_NOTES_0.8.0-rc.1_compile_hotfix.md').lower())

if __name__=='__main__': unittest.main()
