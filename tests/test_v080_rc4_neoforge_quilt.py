"""RC4 source contract tests; real Rust builds and Java installs remain manual QA."""
import json
import re
import tomllib
import unittest
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def src(f):return (ROOT/f).read_text(encoding='utf8')

class RC4NeoForgeQuilt(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.versions=src('src-tauri/src/versions.rs')
        cls.installer=src('src-tauri/src/install.rs')
        cls.ui=src('src/App.tsx')

    def test_version_tag_consistency(self):
        for f in ['package.json','src-tauri/tauri.conf.json']:
            self.assertEqual(json.loads(src(f))['version'],'0.8.0-rc.8')
        self.assertEqual(tomllib.loads(src('src-tauri/Cargo.toml'))['package']['version'],'0.8.0-rc.8')
        self.assertIn('v0.8.0-rc.8',self.ui)

    def test_plugin_unneeded_mut_warning_fixed(self):
        plugin=src('src-tauri/src/plugins.rs')
        self.assertNotIn('let mut archive=zip::ZipArchive::new(jar)',plugin)
        self.assertIn('let archive=zip::ZipArchive::new(jar)',plugin)

    def test_maven_metadata_is_official(self):
        self.assertIn('maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml',self.versions)
        self.assertIn('neoforge_builds(&text,game)',self.versions)
        self.assertIn('No official NeoForge builds match Minecraft',self.versions)

    def test_neoforge_version_family_strict(self):
        for code in ['fn neoforge_prefix(', 'fn neoforge_builds(', 'let suffix=v.strip_prefix(&prefix)?',
                     'if !v.starts_with(&prefix)', 'format!("{major}.{minor}.{patch}.")', 'builds.reverse()']:
            self.assertIn(code,self.versions)
        self.assertIn('neoforge_prefixes_and_version_mapping',self.versions)

    def test_neoforge_official_installer_must_be_verified(self):
        for code in ['maven.neoforged.net/releases/net/neoforged/neoforge/{build}/neoforge-{build}-installer.jar',
                     'NeoForge Maven SHA-256 is unavailable; refusing unverified installer',
                     'download(&app,&state,&url,&jar,&task,Some(&checksum)',
                     'run_installer(java_path,&jar,&stage).await?', 'forge_args(&stage)?']:
            self.assertIn(code,self.installer)

    def test_quilt_meta_versions_and_stability(self):
        for code in ['meta.quiltmc.org/v3/versions','fn quilt_builds(', 'item.get("loader")?',
                     'version=loader.get("version")?', 'No Quilt loader builds available']:
            self.assertIn(code,self.versions)
        self.assertIn('quilt_loader_metadata_uses_exact_game_versions',self.versions)

    def test_quilt_official_installer_sha256(self):
        for code in ['pub async fn quilt_installer(', 'get("hashes")', 'get("sha256")',
                     'url.host_str()==Some("maven.quiltmc.org")',
                     'No verified stable Quilt installer']:
            self.assertIn(code,self.versions)
        self.assertIn('download(app,state,&url,&installer,task,Some(&checksum)',self.installer)

    def test_quilt_loader_explicit_and_launcher_present(self):
        for code in ['.args(["install","server",game,loader,"--download-server"])',
                     'nested.join("quilt-server-launch.jar")', 'fs::rename(&src,&dest)',
                     'if src.is_symlink()', 'fs::remove_file(&installer)',
                     'Ok("quilt-server-launch.jar".into())']:
            self.assertIn(code,self.installer)

    def test_installer_bounded_and_new_server_only(self):
        for code in ['Duration::from_secs(900)', 'kill_on_drop(true)',
                     'if final_path.exists()', 'if !input.eula_accepted',
                     'fs::rename(&stage,&final_path)']:
            self.assertIn(code,self.installer)

    def test_mod_search_and_modrinth_pack_filters(self):
        for f in ['src-tauri/src/mods.rs','src-tauri/src/modpack_online.rs']:
            s=src(f)
            for key in ['neoforge','quilt','fabric','forge']:
                self.assertIn(f'"{key}"',s)

    def test_modpack_index_exact_loader_keys(self):
        code=src('src-tauri/src/modpacks.rs')
        for mapping in ['"fabric"=>"fabric-loader"','"forge"=>"forge"',
                        '"neoforge"=>"neoforge"','"quilt"=>"quilt-loader"']:
            self.assertIn(mapping,code)
        self.assertIn('pack.dependencies.get(expected)!=Some(&server.loader_version)',code)
        self.assertIn('Modpack also requires a different loader',code)

    def test_ui_creation_and_filters(self):
        for key in ['fabric','forge','neoforge','quilt']:
            self.assertIn(f'<option value="{key}">',self.ui)
        self.assertIn("['fabric','forge','neoforge','quilt'].includes(server.loader)",self.ui)
        self.assertIn('softwareNeoForgeHint',self.ui)
        self.assertIn('softwareQuiltHint',self.ui)

    def test_types_and_backup_restore(self):
        types=src('src/lib/types.ts')
        self.assertIn("'fabric'|'forge'|'neoforge'|'quilt'",types)
        backups=src('src-tauri/src/backups.rs')
        self.assertIn('"neoforge","quilt"',backups)

    def test_translations_are_equal(self):
        content=src('src/lib/i18n.ts')
        en=content.split('const en = {',1)[1].split('} as const;',1)[0]
        tr=content.split('const tr: Record<TranslationKey,string> = {',1)[1].split('\n};',1)[0]
        parse=lambda x:set(re.findall(r'(?:^|,)\s*([A-Za-z][A-Za-z0-9]*):(?=[\'\"])',x,re.M))
        self.assertEqual(parse(en),parse(tr))
        for key in ['softwareNeoForgeHint','softwareQuiltHint']:
            self.assertIn(key,parse(en))

    def test_no_early_publication(self):
        notes=src('PATCH_NOTES_0.8.0-rc.4.md')
        self.assertIn('DO NOT push',notes)
        self.assertIn('DO NOT publish',notes)
        self.assertIn('NOT COMPLETED',src('docs/QA_RC4.md'))

if __name__=='__main__': unittest.main()
