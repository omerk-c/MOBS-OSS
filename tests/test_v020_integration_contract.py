"""Dependency-free checks of v0.2 integration contracts.
These tests do NOT replace real Rust compilation or live server checks.
"""
import re
import unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]

def text(path): return (ROOT/path).read_text(encoding='utf-8')

class V020Contracts(unittest.TestCase):
    def test_english_new_install_default_and_tr_persisted(self):
        model=text('src-tauri/src/model.rs')
        storage=text('src-tauri/src/storage.rs')
        self.assertIn('language: "en"',model)
        self.assertIn('["en", "tr"]',storage)
    def test_commands_registered(self):
        lib=text('src-tauri/src/lib.rs')
        for name in ['delete_server','resolve_mod_install','install_mod','search_mods','inspect_modpack','import_modpack']:
            with self.subTest(name=name): self.assertIn(f'::{name}',lib)
    def test_mod_safety_guards(self):
        source=text('src-tauri/src/mods.rs')
        for token in ['"sha512"','cdn.modrinth.com','confirmed_version_ids','ensure_stopped','incompatible','optional','hard_link','MAX_DEPS']:
            with self.subTest(token=token): self.assertIn(token,source)
    def test_modpack_path_guards(self):
        source=text('src-tauri/src/modpacks.rs')
        for token in ['safe_path','MAX_UNPACKED','MAX_ARCHIVE','fingerprint','server-overrides/','client-overrides/','is_symlink','hard_link']:
            with self.subTest(token=token): self.assertIn(token,source)
    def test_remove_server_defaults_to_non_destructive_and_requires_extra_confirmation_for_permanent_delete(self):
        source=text('src-tauri/src/runtime.rs')
        section=source.split('pub fn delete_server')[1].split('#[cfg(test)]')[0]
        self.assertIn('fs::rename',section)
        self.assertIn('let permanent=delete_files.unwrap_or(false)',section)
        self.assertIn('verify_permanent_target',section)
        self.assertIn('confirm_path.as_deref()',section)
        self.assertIn('fs::remove_dir_all(&staged)',section)
        self.assertIn('storage::delete',section)
    def test_ui_commands_and_navigation(self):
        source=text('src/App.tsx')
        for command in ['delete_server','resolve_mod_install','install_mod','search_mods','inspect_modpack','import_modpack']:
            self.assertIn(f"'{command}'",source)
        for page in ['dashboard','servers','create','mods','modpacks','downloads','settings','about']:
            self.assertIn(f"page:'{page}'",source)
    def test_language_key_lookup(self):
        loc=text('src/lib/i18n.ts')
        en,tr=loc.split('const en = {',1)[1].split('} as const;',1)[0],loc.split('const tr: Record<TranslationKey,string> = {',1)[1].split('};',1)[0]
        used=set(re.findall(r"\bt\('([a-zA-Z][a-zA-Z0-9]*)'\)",text('src/App.tsx')))
        for key in used:
            with self.subTest(key=key):
                self.assertIn(f'{key}:',en)
                self.assertIn(f'{key}:',tr)

if __name__=='__main__':unittest.main()
