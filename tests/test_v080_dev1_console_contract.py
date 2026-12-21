"""Source-contract regression tests; native compilation still requires Rust/Node on a PC."""
from pathlib import Path
import json
import unittest

ROOT=Path(__file__).resolve().parents[1]

class V080Dev1ConsoleContracts(unittest.TestCase):
    def test_version_bump_consistency(self):
        self.assertEqual(json.loads((ROOT/'package.json').read_text(encoding='utf-8'))['version'],'0.8.0-rc.8')
        self.assertEqual(json.loads((ROOT/'src-tauri/tauri.conf.json').read_text(encoding='utf-8'))['version'],'0.8.0-rc.8')
        self.assertIn('version = "0.8.0-rc.8"',(ROOT/'src-tauri/Cargo.toml').read_text(encoding='utf-8'))

    def test_console_history_bounded_and_exposed(self):
        runtime=(ROOT/'src-tauri/src/runtime.rs').read_text(encoding='utf-8')
        for fragment in ['CONSOLE_HISTORY_LIMIT:usize=2000','CONSOLE_MAX_LINE_CHARS:usize=16384',
                         'history.push_back(event.clone())', 'while history.len()>CONSOLE_HISTORY_LIMIT',
                         'get_console_history(', 'clear_console_history(', 'timestamp_ms:u64', 'sequence:u64']:
            self.assertIn(fragment,runtime)
        lib=(ROOT/'src-tauri/src/lib.rs').read_text(encoding='utf-8')
        self.assertIn('runtime::get_console_history',lib)
        self.assertIn('runtime::clear_console_history',lib)
        self.assertIn('console_history:',lib)

    def test_cross_platform_pipes_and_no_shell(self):
        runtime=(ROOT/'src-tauri/src/runtime.rs').read_text(encoding='utf-8')
        for fragment in ['Stdio::piped()', 'stdin.write_all(', 'emit_pipe(', 'publish_console(']:
            self.assertIn(fragment,runtime)
        self.assertNotIn('sh -c',runtime)
        self.assertNotIn('cmd /C',runtime)

    def test_frontend_history_retrieval_filter_search_scrolling(self):
        frontend=(ROOT/'src/App.tsx').read_text(encoding='utf-8')
        for fragment in ["call<ConsoleLine[]>('get_console_history'", "call('clear_console_history'",
                         'mergeConsoleLines', 'consoleSearch', 'consoleFilter', 'consoleAutoScroll',
                         'consoleViewport', 'historyCursor', 'line.timestamp_ms']:
            self.assertIn(fragment,frontend)
        types=(ROOT/'src/lib/types.ts').read_text(encoding='utf-8')
        self.assertIn('sequence:number;timestamp_ms:number',types)

    def test_bilingual_console_strings(self):
        strings=(ROOT/'src/lib/i18n.ts').read_text(encoding='utf-8')
        self.assertIn("consoleSearch:'Search console logs…'",strings)
        self.assertIn("consoleSearch:'Konsol çıktısında ara…'",strings)

if __name__=='__main__':
    unittest.main()
