"""RC2 source-contract checks. Rust unit tests & real download tests require cargo on a test host."""
import json
import re
import tomllib
import unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def src(path):return (ROOT/path).read_text(encoding='utf-8')

class RC2ServerSoftware(unittest.TestCase):
    def test_release_versions_match_every_manifest(self):
        self.assertEqual(json.loads(src('package.json'))['version'],'0.8.0-rc.8')
        self.assertEqual(json.loads(src('src-tauri/tauri.conf.json'))['version'],'0.8.0-rc.8')
        self.assertEqual(tomllib.loads(src('src-tauri/Cargo.toml'))['package']['version'],'0.8.0-rc.8')
        self.assertIn('MOBS v0.8.0-rc.8',src('src/App.tsx'))

    def test_backend_registers_software_provider(self):
        self.assertIn('mod server_software;',src('src-tauri/src/lib.rs'))
        assert '"vanilla" | "paper" | "spigot" | "purpur"' in src('src-tauri/src/versions.rs')

    def test_create_all_six_flavors_without_lowering_eula_or_java_checks(self):
        s=src('src-tauri/src/install.rs')
        for kind in ['fabric','forge','vanilla','paper','spigot','purpur']:
            self.assertIn('"'+kind+'"',s)
        for token in ['input.eula_accepted', 'java::probe(java_path)', 'versions::required_java', 'list.cached', 'final_path.exists()', 'mobs-staging-']:
            self.assertIn(token,s)

    def test_version_build_is_revalidated_before_download(self):
        s=src('src-tauri/src/install.rs')
        self.assertIn('available.iter().any(|v|v.version==input.loader_version)',s)
        self.assertIn('resolve_artifact(&state.http,&input.loader,&input.game_version,&version_url,&input.loader_version)',s)
        self.assertIn('let version_url=if input.loader=="velocity"',s)

    def test_paper_official_v3_with_stable_filter_and_sha256(self):
        p=src('src-tauri/src/server_software.rs')
        self.assertIn('https://fill.papermc.io/v3/projects/paper/versions/',p)
        self.assertIn('Some("STABLE")',p)
        self.assertIn('get("server:default")',p)
        self.assertIn('get("sha256")',p)
        self.assertIn('fill-data.papermc.io',p)

    def test_purpur_official_v2_and_build_list(self):
        p=src('src-tauri/src/server_software.rs')
        self.assertIn('https://api.purpurmc.org/v2/purpur/',p)
        self.assertIn('get("latest")',p)
        self.assertIn('get("all")',p)
        self.assertIn('{build}/download',p)

    def test_vanilla_official_metadata_and_sha1(self):
        p=src('src-tauri/src/server_software.rs')
        for token in ['piston-meta.mojang.com','piston-data.mojang.com','launcher.mojang.com','get("sha1")','sha_valid(expected,40)']:
            self.assertIn(token,p)
        self.assertIn('sha1 = "0.10"',src('src-tauri/Cargo.toml'))

    def test_spigot_only_local_buildtools_not_redistributed_jar(self):
        s=src('src-tauri/src/install.rs')
        for token in ['Spigot BuildTools requires Git', 'hub.spigotmc.org/jenkins/job/BuildTools', '"--rev"', '"--final-name"', '"spigot-server.jar"','remove_dir_all(&work)', 'Duration::from_secs(1800)']:
            self.assertIn(token,s)
        self.assertIn('game.kind!="release"',s)
        self.assertNotIn('spigot-server.jar";\n        let jar=stage.join(jar_name)',s)

    def test_downloads_are_https_host_restricted_bounded_and_checked(self):
        s=src('src-tauri/src/install.rs')
        v=src('src-tauri/src/versions.rs')
        for token in ['url.scheme() == "https"', 'url.port().is_none()', 'url.username().is_empty()', 'url.password().is_none()', 'hosts.iter().any', 'Policy::custom', 'approved_artifact_url(attempt.url(), &hosts)']:
            self.assertIn(token,v)
        for token in ['approved_artifact_url(&original,allowed_hosts)', 'artifact_client(allowed_hosts,', 'approved_artifact_url(response.url(),allowed_hosts)', 'response.status().is_success()',  '500_000_000','count.checked_add','Sha256::new()', 'Sha1::new()', 'PK\\x03\\x04', 'SHA-256 mismatch','SHA-1 mismatch','zip::ZipArchive::new']:
            self.assertIn(token,s)

    def test_wizard_groups_server_software_and_enforces_selection(self):
        s=src('src/App.tsx')
        for token in ['softwareStandard','softwarePlugins','softwareModded','softwareBuild','softwareSpigotHint','softwareError','!draft.loader_version']:
            self.assertIn(token,s)
        for kind in ['vanilla','paper','spigot','purpur','fabric','forge']:
            self.assertIn(f'<option value="{kind}">',s)

    def test_frontend_server_type_covers_new_flavors(self):
        s=src('src/lib/types.ts')
        self.assertIn("'fabric'|'forge'|'neoforge'|'quilt'|'vanilla'|'paper'|'spigot'|'purpur'",s)
        self.assertIn('loader:ServerSoftware',s)

    def test_localized_text_parity_and_provider_notes(self):
        s=src('src/lib/i18n.ts')
        en=s.split('const en = {',1)[1].split('} as const;',1)[0]
        tr=s.split('const tr: Record<TranslationKey,string> = {',1)[1].split('\n};',1)[0]
        key=lambda t:set(re.findall(r"(?:^|,)\s*([a-zA-Z][a-zA-Z0-9]*):(?=['\"])",t,re.M))
        self.assertEqual(key(en),key(tr))
        self.assertIn('softwarePaperHint',en)
        self.assertIn('softwarePaperHint',tr)

    def test_external_backup_restores_new_loader_types(self):
        s=src('src-tauri/src/backups.rs')
        self.assertIn('["fabric","forge","neoforge","quilt","vanilla","paper","spigot","purpur","velocity"]',s)

    def test_modpack_loader_constraints_stay_strict_and_plugin_ui_is_later(self):
        s=src('src-tauri/src/modpacks.rs')
        self.assertIn('"fabric"=>"fabric-loader"',s)
        self.assertIn('"forge"=>"forge"',s)
        self.assertIn('Unsupported modpack loader',s)
        self.assertIn('planned for rc.3',src('PATCH_NOTES_0.8.0-rc.2.md'))

    def test_offline_qa_document_and_no_publication(self):
        s=src('docs/QA_RC2.md')
        for label in ['Vanilla','Paper','Purpur','Spigot','Windows','cargo check']:
            self.assertIn(label,s)
        self.assertIn('DO NOT push',src('PATCH_NOTES_0.8.0-rc.2.md'))

if __name__=='__main__':unittest.main()
