"""v0.8.0-dev.5 source contracts; complement (not replace) Rust and UI build tests."""
from pathlib import Path
import json, re, unittest
ROOT=Path(__file__).resolve().parents[1]
def source(path): return (ROOT/path).read_text(encoding='utf-8')

class Dev3FileManager(unittest.TestCase):
    def test_version_consistency(self):
        for path in ['package.json','src-tauri/tauri.conf.json']:
            self.assertEqual(json.loads(source(path))['version'],'0.8.0-rc.8')
        self.assertIn('version = "0.8.0-rc.8"',source('src-tauri/Cargo.toml'))
        self.assertIn('MOBS v0.8.0-rc.8',source('src/App.tsx'))

    def test_command_registration(self):
        lib=source('src-tauri/src/lib.rs')
        self.assertIn('mod file_manager;',lib)
        for name in ['list_server_files','read_server_file','save_server_file']:
            self.assertIn(f'file_manager::{name}',lib)
            self.assertIn(f"'{name}'",source('src/App.tsx'))

    def test_rejects_escape_and_symlinks(self):
        code=source('src-tauri/src/file_manager.rs')
        for expr in ['relative_components','Component::Normal','component', 'symlink_metadata',
                     'file_type().is_symlink()', 'fs::canonicalize', 'canonical.starts_with(&canonical_root)', 'let canonical_root=fs::canonicalize(root)',
                     'MAX_ENTRIES: usize = 500', 'MAX_TEXT_BYTES: u64 = 1_048_576']:
            self.assertIn(expr,code)
        self.assertNotIn('Command::new(',code)
        self.assertNotIn('remove_dir_all',code.split('#[cfg(test)]')[0])

    def test_revision_conflict_and_safe_save(self):
        code=source('src-tauri/src/file_manager.rs')
        for token in ['expected_sha256','hash(&original)!=expected_sha256',
                      'backup_lock.try_lock()', 'state.processes.lock()', 'child.try_wait()',
                      'create_new(true)', 'backup.sync_all()', 'staged.sync_all()',
                      'fs::rename(&temp,&path)', 'online_mode_allowed(&path,&content)']:
            self.assertIn(token,code)
        self.assertIn('Stop the Minecraft server before editing',code)

    def test_ui_wiring_and_i18n(self):
        app=source('src/App.tsx')
        self.assertIn("'console'|'performance'|'files'|'players'|'config'|'mods'",app)
        self.assertIn("serverTab==='files'",app)
        self.assertIn('ServerFileManager key={selected.id}',app)
        self.assertIn('expectedSha256:document.sha256',app)
        self.assertIn('window.confirm',app)
        translations=source('src/lib/i18n.ts')
        for key in ['filesTab','filesTitle','filesLead','filesSave','filesRunning','filesChanged','filesBackup','filesLink']:
            self.assertEqual(len(re.findall(r'\b'+key+r':',translations)),2,key)

if __name__=='__main__':unittest.main()
