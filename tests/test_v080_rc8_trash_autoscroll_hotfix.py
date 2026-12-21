"""Cross-volume MOBS trash and user-controlled console auto-scroll."""
from pathlib import Path
import unittest

ROOT=Path(__file__).resolve().parents[1]

def read(path):return (ROOT/path).read_text(encoding='utf-8')

class TrashAndAutoScrollHotfix(unittest.TestCase):
    def test_trash_prefers_central_but_falls_back_to_hidden_server_dir(self):
        backend=read('src-tauri/src/file_manager.rs')
        self.assertIn('move_to_mobs_trash(&source, name, &server_trash, &root)',backend)
        self.assertIn('let local_dir = server_root.join(".mobs-trash");',backend)
        self.assertIn('fs::rename(source, &destination)',backend)
        self.assertIn('checked_trash_directory',backend)
        self.assertIn('file_type().is_symlink() || !meta.is_dir()',backend)
        self.assertIn('ensure_unused(&destination)',backend)
        self.assertIn('Original item has not been deleted',backend)
        self.assertIn('trash_path: Some(destination.to_string_lossy().to_string())',backend)
        self.assertIn('trash_fallback_handles_actual_cross_device_rename_when_available',backend)
        self.assertNotIn('remove_dir_all',backend.split('#[cfg(test)]')[0])

    def test_backups_exclude_only_hidden_local_trash(self):
        backup=read('src-tauri/src/backups.rs')
        self.assertIn('if dir.as_path() == root && entry.file_name().as_os_str() == std::ffi::OsStr::new(".mobs-trash") { continue; }',backup)
        self.assertIn('fn backup_skips_hidden_local_trash_but_keeps_live_files()',backup)
        self.assertIn('if ty.is_symlink()',backup)

    def test_auto_scroll_only_toggled_by_checkbox(self):
        app=read('src/App.tsx')
        self.assertIn('checked={consoleAutoScroll} onChange={e=>setConsoleAutoScroll(e.target.checked)}',app)
        self.assertIn('consoleViewport.current.scrollTop=consoleViewport.current.scrollHeight',app)
        self.assertNotIn('setConsoleAutoScroll(false)',app)
        self.assertNotIn('onScroll={e=>{const el=e.currentTarget;',app)

    def test_private_edition_kept_separate(self):
        backend=read('src-tauri/src/file_manager.rs')
        if (ROOT/'PRIVATE_LOCAL_TEST.md').exists():
            self.assertNotIn('MOBS requires online-mode=true for official Minecraft account verification',backend)
        else:
            self.assertIn('MOBS requires online-mode=true for official Minecraft account verification',backend)

if __name__=='__main__':unittest.main()
