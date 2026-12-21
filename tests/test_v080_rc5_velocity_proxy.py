"""rc.5 contract and security regression checks.

These checks do not replace `cargo check`, `cargo test`, a running proxy or Windows/Linux QA.
"""
import json
from pathlib import Path
import re
import subprocess
import tomllib
import unittest

ROOT=Path(__file__).resolve().parents[1]
def source(name:str)->str: return (ROOT/name).read_text(encoding='utf-8')

class VelocitySourceContracts(unittest.TestCase):
    def test_versions_are_consistent(self):
        self.assertEqual(json.loads(source('package.json'))['version'],'0.8.0-rc.9')
        self.assertEqual(tomllib.loads(source('src-tauri/Cargo.toml'))['package']['version'],'0.8.0-rc.9')
        self.assertEqual(json.loads(source('src-tauri/tauri.conf.json'))['version'],'0.8.0-rc.9')

    def test_velocity_has_separate_release_list_not_mojang_versions(self):
        s=source('src-tauri/src/server_software.rs')
        self.assertIn('pub async fn velocity_versions(',s)
        self.assertIn('https://fill.papermc.io/v3/projects/velocity',s)
        self.assertIn('get("versions")',s)
        self.assertIn('velocity_java_requirement(v).is_some()',s)
        self.assertIn('!v.contains(\'-\')',s)

    def test_official_stable_builds_and_checksums(self):
        s=source('src-tauri/src/server_software.rs')
        self.assertIn('https://fill.papermc.io/v3/projects/velocity/versions/{game}/builds',s)
        self.assertIn('Some("STABLE")',s)
        self.assertIn('get("server:default")',s)
        self.assertIn('get("sha256")',s)
        self.assertIn('fill-data.papermc.io',s)
        self.assertIn('return Err("Untrusted Fill API download URL"',s)

    def test_java_requirements_are_proxy_version_specific(self):
        s=source('src-tauri/src/server_software.rs')
        for t in ['3=>Some(21)','4=>Some(25)','_=>None']:
            self.assertIn(t,s)
        java=source('src-tauri/src/java.rs')
        self.assertIn('server.loader=="velocity"',java)
        self.assertIn('velocity_java_requirement(&server.game_version)',java)

    def test_create_proxy_revalidates_build_and_java(self):
        s=source('src-tauri/src/install.rs')
        for t in ['"velocity"','velocity_versions(&state.http)','available.iter().any(|v|v.version==input.loader_version)',
                  'java::probe(java_path)','found.major<need','resolve_artifact(&state.http,&input.loader',
                  '"velocity.jar"','"fill-data.papermc.io"','Sha256::new()']:
            self.assertIn(t,s)

    def test_proxy_has_no_game_server_eula_file(self):
        s=source('src-tauri/src/install.rs')
        self.assertIn('if input.loader!="velocity" {',s)
        self.assertIn('stage.join("eula.txt")',s)
        self.assertIn('stage.join("server.properties")',s)
        self.assertIn('if !input.eula_accepted',s)

    def test_new_install_staging_remains_isolated(self):
        s=source('src-tauri/src/install.rs')
        for t in ['final_path.exists()', 'mobs-staging-', 'fs::rename(&stage,&final_path)',
                  'output.with_extension("part")', 'zip::ZipArchive::new']:
            self.assertIn(t,s)

    def test_velocity_launch_and_normal_stop(self):
        s=source('src-tauri/src/runtime.rs')
        self.assertIn('if server.loader!="velocity"&&!has_nogui {cmd.arg("nogui");}',s)
        self.assertIn('b"shutdown\\n"',s)
        self.assertIn('b"stop\\n"',s)
        self.assertIn('watch_managed_process(app.clone(),id.clone(),session)',s)
        self.assertIn('matches!(command.trim(),"shutdown"|"/shutdown"|"end"|"/end")',s)
        self.assertIn('watch_requested_stop(app,id,session)',s)

    def test_no_eula_required_for_proxy_launch(self):
        s=source('src-tauri/src/runtime.rs')
        self.assertIn('if server.loader!="velocity" {',s)
        self.assertIn('root.join("eula.txt")',s)
        self.assertIn('real.join("velocity.jar")',s)

    def test_config_is_not_auto_generated_or_secret_overwritten(self):
        s=source('src-tauri/src/velocity.rs')
        self.assertIn('Start and stop Velocity once to generate velocity.toml',s)
        self.assertIn('fn rewrite_backends(',s)
        self.assertNotRegex(s,r'fs::write\([^\n]*forwarding\.secret')
        self.assertNotIn('"online-mode"',s.split('fn rewrite_backends(',1)[1].split('fn get_velocity_config(',1)[0].split('fn preserving_other_toml_options',1)[0])

    def test_config_requires_stopped_proxy_and_file_guard(self):
        s=source('src-tauri/src/velocity.rs')
        for token in ['backup_lock.try_lock()', 'processes.get_mut(&server_id)',
                      'child.try_wait()', 'Stop the proxy before editing backends']:
            self.assertIn(token,s)

    def test_config_optimistic_concurrency_and_atomic_write(self):
        s=source('src-tauri/src/velocity.rs')
        for t in ['Sha256::digest', 'fingerprint(&original)!=expected_fingerprint',
                  'create_new(true)', 'write_all(updated.as_bytes())', 'sync_all()',
                  'fs::rename(&temporary,&file)', 'fs::remove_file(&temporary)']:
            self.assertIn(t,s)

    def test_config_validates_backend_names_and_addresses(self):
        s=source('src-tauri/src/velocity.rs')
        for t in ['MAX_BACKENDS: usize = 32','fn backend_name(', 'fn backend_address(',
                  'port.parse::<u16>()', 'let mut names=HashSet::new()', 'let mut addresses=HashSet::new()',
                  'let mut seen=HashSet::new()', 'Duplicate backend name','Duplicate backend address']:
            self.assertIn(t,s)

    def test_config_preservation_has_rust_unit_tests(self):
        s=source('src-tauri/src/velocity.rs')
        for t in ['fn preserving_other_toml_options()', 'fn rejects_empty_and_duplicate_routes()',
                  'fn empty_toml_server_section_fails()', 'player-info-forwarding-mode',
                  'forwarding-secret-file', 'compression-level']:
            self.assertIn(t,s)

    def test_tauri_commands_are_connected(self):
        s=source('src-tauri/src/lib.rs')
        for t in ['mod velocity;', 'velocity_versions,', 'velocity::get_velocity_config,velocity::save_velocity_backends']:
            self.assertIn(t,s)

    def test_frontend_browse_create_and_proxy_tab(self):
        s=source('src/App.tsx')
        for t in ["value=\"velocity\"", "call<string[]>('velocity_versions')",
                  "draft.loader==='velocity'?velocityReleases", "id:'proxy'", "serverTab==='proxy'",
                  "setServerTab('console')", "get_velocity_config", "save_velocity_backends"]:
            self.assertIn(t,s)

    def test_frontend_hides_game_features_for_proxy(self):
        s=source('src/App.tsx')
        self.assertIn("selected.loader!=='velocity'",s)
        self.assertIn("draft.loader!=='velocity'&&!draft.eula_accepted",s)
        self.assertIn("isModdedServer=(server:Server)=>['fabric','forge','neoforge','quilt'].includes(server.loader)",s)
        self.assertIn("isPluginServer=(server:Server)=>['paper','spigot','purpur'].includes(server.loader)",s)

    def test_translation_keys_equal_for_en_and_tr(self):
        script=r'''const fs=require('fs'),ts=require('typescript');
const src=fs.readFileSync('src/lib/i18n.ts','utf8'),tree=ts.createSourceFile('i18n.ts',src,ts.ScriptTarget.Latest,true);
const out={};for(const stmt of tree.statements){if(!ts.isVariableStatement(stmt))continue;
  for(const decl of stmt.declarationList.declarations){const name=decl.name.getText(tree);
    if(name==='en'||name==='tr'){let node=decl.initializer;
      if(ts.isAsExpression(node))node=node.expression;
      out[name]=node.properties.map(p=>p.name.getText(tree)).sort();}}}
process.stdout.write(JSON.stringify(out));'''
        result=subprocess.run(['node','-e',script],cwd=ROOT,capture_output=True,text=True,check=True)
        keys=json.loads(result.stdout)
        self.assertEqual(keys['en'],keys['tr'])
        for key in ['velocityRelease','velocityBackendsTitle','velocitySecurityHint','velocityFirstLaunch','velocityMoveUp']:
            self.assertIn(key,keys['en'])

    def test_backup_restore_supports_proxy(self):
        s=source('src-tauri/src/backups.rs')
        self.assertIn('"velocity"',s)
        self.assertIn('!safe_zip_name(Path::new(&s.launch_target))',s)

    def test_documents_do_not_claim_os_qa_or_publish(self):
        notes=source('PATCH_NOTES_0.8.0-rc.8.md')
        qa=source('docs/QA_RC5.md')
        road=source('docs/ROADMAP.md')
        self.assertIn('DO NOT push',notes)
        self.assertIn('NOT COMPLETED',qa)
        self.assertIn('NOT COMPLETED',road)
        self.assertIn('Windows',qa)
        self.assertIn('Linux',qa)
        self.assertIn('“yayınla”',notes)

if __name__=='__main__':unittest.main()
