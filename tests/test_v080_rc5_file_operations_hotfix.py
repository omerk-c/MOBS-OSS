"""File manager mutation regression: source checks complement Rust unit tests."""
from pathlib import Path
import unittest

ROOT=Path(__file__).resolve().parents[1]
def source(path):return (ROOT/path).read_text(encoding='utf-8')

class FileOperationsHotfix(unittest.TestCase):
    def test_native_commands_registered_and_called(self):
        lib=source('src-tauri/src/lib.rs');app=source('src/App.tsx')
        for command in ('rename_server_entry','copy_server_entry','move_server_entry','trash_server_entry'):
            self.assertIn(f'file_manager::{command}',lib)
            self.assertIn(f"'{command}'",app)
            self.assertIn(f'pub fn {command}',source('src-tauri/src/file_manager.rs'))
        self.assertIn('ServerFileOperationResult',source('src/lib/types.ts'))

    def test_safe_mutations_and_recovery(self):
        rs=source('src-tauri/src/file_manager.rs')
        for guard in ('relative_components(name, false)', 'cleaned.components().count() != 1',
                      'safe_path(root, directory, true)', 'ensure_unused(&destination)',
                      'backup_lock.try_lock()', 'require_stopped(&state, &server_id)',
                      'copy_tree_checked', 'MAX_COPY_ENTRIES', 'MAX_COPY_BYTES',
                      'source.is_dir() && parent.starts_with(&source)',
                      'source.is_dir() && destination.starts_with(&source)',
                      'check_online_file_target(&source, &destination, &root)',
                      'file_type().is_symlink()', 'fs::symlink_metadata',
                      'file-trash', 'trash_path', 'cleanup_staging(&staging)'):
            self.assertIn(guard,rs,guard)
        self.assertNotIn('remove_dir_all',rs.split('#[cfg(test)]')[0])

    def test_ui_selection_clipboard_confirm(self):
        app=source('src/App.tsx')
        for token in ("setClipboard({path:selection.relative_path,mode:'copy'})",
                      "setClipboard({path:selection.relative_path,mode:'move'})",
                      "window.confirm(`${t('filesTrashConfirm')}",
                      "window.prompt(t('filesRenamePrompt')",
                      'clipboard.mode',"destinationDir:folder",'entry.is_symlink',
                      "t('filesSelect')", "t('filesPaste')"):
            self.assertIn(token,app,token)

    def test_translations_and_edition_safety(self):
        words=source('src/lib/i18n.ts')
        for key in ('filesRename','filesCopy','filesCut','filesPaste','filesDelete',
                    'filesSelectHint','filesTrashConfirm','filesTrashed','filesActionsHint'):
            self.assertEqual(words.count(key+':'),2,key)
        backend=source('src-tauri/src/file_manager.rs')
        if (ROOT/'PRIVATE_LOCAL_TEST.md').exists():
            self.assertNotIn('MOBS requires online-mode=true for official Minecraft account verification',backend)
        else:
            self.assertIn('MOBS requires online-mode=true for official Minecraft account verification',backend)

if __name__=='__main__': unittest.main()
