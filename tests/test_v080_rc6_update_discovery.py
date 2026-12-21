from pathlib import Path
import json
import unittest
import tomllib

ROOT = Path(__file__).resolve().parents[1]

class UpdateDiscoveryTests(unittest.TestCase):
    def read(self, rel):return (ROOT/rel).read_text(encoding='utf8')
    def test_versions_are_aligned(self):
        self.assertEqual(json.loads(self.read('package.json'))['version'],'0.8.0-rc.9')
        self.assertEqual(tomllib.loads(self.read('src-tauri/Cargo.toml'))['package']['version'],'0.8.0-rc.9')
        self.assertEqual(json.loads(self.read('src-tauri/tauri.conf.json'))['version'],'0.8.0-rc.9')
    def test_real_separate_splash_window(self):
        c = json.loads(self.read('src-tauri/tauri.conf.json'))
        self.assertEqual([w['label'] for w in c['app']['windows']],['main','splashscreen'])
        self.assertFalse(c['app']['windows'][0]['visible'])
        self.assertEqual(c['app']['windows'][1]['url'],'splash.html')
        self.assertTrue((ROOT/'src/splash.ts').is_file())
        self.assertTrue((ROOT/'public/mobs-icon.png').is_file())
        self.assertIn('splash',self.read('vite.config.ts'))
    def test_robust_splash_failsafe(self):
        lib=self.read('src-tauri/src/lib.rs'); splash=self.read('src/splash.ts')
        self.assertIn('finish_splash',lib)
        self.assertIn('Duration::from_secs(9)',lib)
        self.assertIn('window.setTimeout',splash)
        self.assertIn('6500',splash)
        self.assertIn('main.show()',lib)
    def test_only_gets_published_releases_and_prevents_arbitrary_urls(self):
        code=self.read('src-tauri/src/update_feed.rs')
        self.assertIn('https://api.github.com/repos/{owner}/{repo}/releases?per_page=30',code)
        self.assertIn('release.draft',code)
        self.assertIn('Version::parse(tag)',code)
        self.assertIn('current.pre.is_empty()',code)
        self.assertIn('version <= *current',code)
        self.assertIn('https://github.com/{owner}/{repo}/releases/tag/{tag}',code)
        self.assertIn('b"._-".contains(&b)',code)
        self.assertNotIn('release.html_url',code)
    def test_network_resilience_bounded_and_read_only(self):
        code=self.read('src-tauri/src/update_feed.rs')
        for t in ['Duration::from_secs(4)','MAX_RESPONSE_BYTES','MOBS can start offline','No published GitHub Releases']:
            self.assertIn(t,code)
        for forbidden in ['.post(','.put(','.delete(','.patch(','std::process::Command', 'std::fs::write', 'install_update', 'download_and_install']:
            self.assertNotIn(forbidden,code)
    def test_skip_tag_is_verified_and_stored_safely(self):
        lib=self.read('src-tauri/src/lib.rs');model=self.read('src-tauri/src/model.rs')
        self.assertIn('report.release_tag.as_deref()!=Some(tag.as_str())',lib)
        self.assertIn('settings.skipped_update_tag=tag',lib)
        self.assertIn('storage::save_settings(&state.data_dir,&settings)',lib)
        self.assertIn('#[serde(default)]',model)
        self.assertIn('pub skipped_update_tag: String',model)
    def test_app_shows_update_alert_and_manual_check(self):
        app=self.read('src/App.tsx')
        for t in ['get_last_update_check','check_for_updates','skip_update_version','openUpdateRelease','updateCheck.skipped','updateNoAuto','updateTitle','updateChecking']:
            self.assertIn(t,app)
    def test_splash_has_no_auto_install(self):
        for file in ('src/splash.ts','src-tauri/src/update_feed.rs'):
            s=self.read(file)
            self.assertNotIn("'install_update'",s)
            self.assertNotIn('plugin-updater',s)
        self.assertIn('tauri-plugin-updater',self.read('src-tauri/Cargo.toml'))
    def test_capabilities_scope_windows_and_github(self):
        cap=json.loads(self.read('src-tauri/capabilities/default.json'))
        self.assertEqual(cap['windows'],['main','splashscreen'])
        rules=[p for p in cap['permissions'] if isinstance(p,dict) and p.get('identifier')=='opener:allow-open-url']
        self.assertEqual(len(rules),1)
        self.assertIn({'url':'https://github.com/omerk-c/MOBS-OSS/releases/tag/*'},rules[0]['allow'])
    def test_snapshot_disables_release_discovery_before_network(self):
        code=self.read('src-tauri/src/update_feed.rs')
        self.assertIn('UPDATES_ENABLED: bool = false',code)
        self.assertLess(code.index('if !UPDATES_ENABLED'),code.index('client.get(&endpoint)'))
        self.assertIn('snapshot_disables_remote_checks',code)

    def test_cargo_semver_unit_tests_supplied(self):
        code=self.read('src-tauri/src/update_feed.rs')
        for t in ['prefers_highest_newer_semver_not_api_order','stable_ignores_prerelease_and_drafts','release_tags_must_be_semver']:
            self.assertIn(t,code)

if __name__=='__main__':unittest.main()
