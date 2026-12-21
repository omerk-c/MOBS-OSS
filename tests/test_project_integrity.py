"""Fast, standard-library-only checks; not a replacement for actual Rust/Tauri tests."""
import json
import unittest
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
class RepoIntegrity(unittest.TestCase):
    def test_config_json(self):
        for file in ['package.json','tsconfig.json','src-tauri/tauri.conf.json','src-tauri/tauri.windows.conf.json','src-tauri/tauri.linux.conf.json','src-tauri/capabilities/default.json']:
            with self.subTest(file=file):
                self.assertIsInstance(json.loads((ROOT/file).read_text(encoding='utf-8')),dict)
    def test_no_python_backend(self):
        self.assertTrue((ROOT/'src-tauri/src/install.rs').exists())
        self.assertFalse((ROOT/'app').exists())
    def test_required_modules(self):
        for module in ['lib','model','storage','versions','java','install','runtime','properties','mods']:
            self.assertTrue((ROOT/f'src-tauri/src/{module}.rs').is_file())
    def test_ci_both_platforms(self):
        ci=(ROOT/'.github/workflows/ci.yml').read_text(encoding='utf-8')
        self.assertIn('ubuntu-24.04',ci)
        self.assertIn('windows-2022',ci)
    def test_source_does_not_bundle_server_jars(self):
        self.assertFalse(list(ROOT.rglob('*.jar')))
    def test_eula_demanded(self):
        self.assertIn('if !input.eula_accepted', (ROOT/'src-tauri/src/install.rs').read_text(encoding='utf-8'))
    def test_no_unsafe_rust_shell_command(self):
        for path in (ROOT/'src-tauri/src').glob('*.rs'):
            self.assertNotIn('sh -c',path.read_text(encoding='utf-8'))
if __name__=='__main__': unittest.main()
