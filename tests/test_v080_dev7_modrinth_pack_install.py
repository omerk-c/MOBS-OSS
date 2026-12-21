"""dev.7 Modrinth modpack catalog/import integration contracts.

Source-level regression tests are not a replacement for Rust compilation or a live
Modrinth/Minecraft install. The app's Rust unit tests cover identifier/URL rules.
"""
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def read(p): return (ROOT / p).read_text(encoding='utf-8')


class Dev7ModpackContracts(unittest.TestCase):
    def test_versions_consistent(self):
        self.assertEqual(json.loads(read('package.json'))['version'], '0.8.0-rc.9')
        self.assertEqual(json.loads(read('src-tauri/tauri.conf.json'))['version'], '0.8.0-rc.9')
        self.assertIn('version = "0.8.0-rc.9"', read('src-tauri/Cargo.toml'))
        self.assertIn('MOBS v0.8.0-rc.9', read('src/App.tsx'))

    def test_online_commands_registered_and_invoked(self):
        lib = read('src-tauri/src/lib.rs')
        ui = read('src/App.tsx')
        for command, module in [
            ('search_modrinth_packs', 'modpack_online'),
            ('list_modrinth_pack_versions', 'modpack_online'),
            ('inspect_remote_modpack', 'modpacks'),
            ('import_remote_modpack', 'modpacks'),
            ('inspect_modpack', 'modpacks'),
            ('import_modpack', 'modpacks'),
        ]:
            self.assertIn(f'{module}::{command}', lib)
            self.assertIn(f"'{command}'", ui)
        self.assertIn('mod modpack_online;', lib)

    def test_search_never_general_purpose_downloads(self):
        src=read('src-tauri/src/modpack_online.rs')
        for token in ['const API:&str="https://api.modrinth.com/v2"',
                      'project_type:modpack', 'Selected Modrinth project is not a modpack',
                      'Only Modrinth modpack URLs are supported',
                      'cdn.modrinth.com', 'pub async fn verified_cached_pack(']:
            self.assertIn(token, src)
        self.assertNotIn('std::process::Command', src)
        self.assertNotIn('shell', src)

    def test_exact_server_compatibility_check_before_download(self):
        src=read('src-tauri/src/modpack_online.rs')
        importer=read('src-tauri/src/modpacks.rs')
        self.assertIn('v.game_versions.iter().any(|g|g==&server.game_version)',src)
        self.assertIn('v.loaders.iter().any(|l|l==&server.loader)',src)
        self.assertIn('if !compatible(&v,server)',src)
        self.assertIn('pack.dependencies.get("minecraft")!=Some(&server.game_version)',importer)
        self.assertIn('pack.dependencies.get(expected)!=Some(&server.loader_version)',importer)
        self.assertIn('pub fn inspect_modpack(',importer)
        self.assertIn('pub async fn inspect_remote_modpack(',importer)

    def test_remote_checksum_size_cache_and_redirect_rules(self):
        src=read('src-tauri/src/modpack_online.rs')
        for token in ['MAX_PACK:u64=256_000_000', 'Sha512::new()',
                      'hash.finalize())!=expected.to_ascii_lowercase()',
                      'reqwest::redirect::Policy::none()',
                      'if received>MAX_PACK',
                      'fs::hard_link(&staging,&final_path)',
                      'if final_path.exists()',
                      'if path.is_symlink()',
                      'fn prune_cache(',
                      'pub fn reviewed_cache(']:
            self.assertIn(token,src)
        self.assertIn('modpack-preview-',src)
        self.assertIn('mobs:installation',src)

    def test_reviewed_plan_and_rollback_preserved(self):
        src=read('src-tauri/src/modpacks.rs')
        for token in ['confirmed_fingerprint', 'plan.fingerprint!=confirmed_fingerprint',
                      'sha256_archive(archive)?!=plan.fingerprint',
                      'mods::verified_download(', 'fs::hard_link(src,&target)',
                      'for p in &added{let _=fs::remove_file(p);}',
                      'let _file_guard=state.backup_lock.lock().await',
                      'let mut processes=state.processes.lock()',
                      'File appeared during import:',
                      'pub async fn import_remote_modpack(',
                      'modpack_online::reviewed_cache(',
                      'config_target(raw)',
                      'env.as_ref().and_then(|e|e.server.as_deref())']:
            self.assertIn(token,src)
        self.assertNotIn('fs::rename(src,&target)',src)

    def test_preview_displays_conflicting_paths_and_blocks_import(self):
        src=read('src-tauri/src/modpacks.rs')
        ui=read('src/App.tsx')
        self.assertIn('pub conflicts:Vec<String>',src)
        self.assertIn('fn enrich_preview(',src)
        self.assertIn('preview.conflicts.push(dest)',src)
        self.assertIn('packPreview.conflicts.length>0',ui)
        self.assertIn("t('packConflicts')",ui)

    def test_both_import_modes_and_optional_files_visible(self):
        ui=read('src/App.tsx')
        for token in ["packSource==='local'", "packSource==='modrinth'",
                      "setPackSource('local')", "setPackSource('modrinth')",
                      'setPackOptional([])', 'packPreview.optional_files.map(',
                      'packVersions.map(', 'packResults.hits.map(',
                      "latestPackTask=progress.find(",
                      "item.id.startsWith('modpack-install-')",
                      "packMustStop", "packLoaderNote"]:
            self.assertIn(token,ui)

    def test_translations_have_new_keys_in_both_languages(self):
        source=read('src/lib/i18n.ts')
        en=source.split('const en = {',1)[1].split('} as const;',1)[0]
        tr=source.split('const tr: Record<TranslationKey,string> = {',1)[1].split('};',1)[0]
        for key in ['packOnline','packLocal','packCatalog','packReference','packVersions',
                    'packSelectVersion','packNoCompatible','packLoaderNote','packMustStop',
                    'packProgress','packConflicts','packItems']:
            self.assertRegex(en,rf'\b{key}:')
            self.assertRegex(tr,rf'\b{key}:')

    def test_rc1_status_fix_still_planned(self):
        roadmap=read('docs/ROADMAP.md')
        self.assertIn('rc.1',roadmap)
        self.assertIn('direct Minecraft Java TCP status ping',roadmap)


if __name__=='__main__': unittest.main()
