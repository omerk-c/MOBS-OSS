"""rc.3 static + SQLite migration contracts (not a substitute for cargo check/live QA)."""
import json
import re
import sqlite3
import tempfile
import unittest
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]

def source(path):return (ROOT/path).read_text(encoding='utf-8')

class Rc3PluginContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plugin_details=source('src/lib/pluginDetails.ts')
        cls.rust=source('src-tauri/src/plugins.rs')
        cls.app=source('src/App.tsx')
        cls.types=source('src/lib/types.ts')

    def test_version_bumped_in_all_manifests(self):
        self.assertEqual(json.loads(source('package.json'))['version'],'0.8.0-rc.9')
        self.assertEqual(json.loads(source('src-tauri/tauri.conf.json'))['version'],'0.8.0-rc.9')
        self.assertIn('version = "0.8.0-rc.9"',source('src-tauri/Cargo.toml'))
        self.assertIn('MOBS v0.8.0-rc.9',self.app)

    def test_tauri_commands_connected(self):
        lib=source('src-tauri/src/lib.rs')
        self.assertIn('mod plugins;',lib)
        for command in ['search_plugins','list_plugin_versions','resolve_plugin_install','install_plugin',
                        'list_installed_plugins','manage_plugin','check_plugin_updates']:
            self.assertIn('plugins::'+command,lib)
            self.assertIn("'"+command+"'",self.app+self.plugin_details)
            self.assertIn('fn '+command+'(',self.rust)

    def test_search_is_plugin_only_and_bounded(self):
        self.assertIn('all_project_types:plugin',self.rust)
        for term in ['versions:', 'categories:', 'filters.offset>480', 'limit","24', 'PLUGIN_CATEGORIES']:
            self.assertIn(term,self.rust)
        self.assertIn('pluginFilters.offset+24',self.app)
        self.assertIn("page==='plugins'",self.app)

    def test_supported_server_families_remain_isolated(self):
        for item in ['paper','spigot','purpur','bukkit']:
            self.assertIn(item,self.rust)
        self.assertIn('Select a Paper, Spigot or Purpur server',self.rust)
        self.assertIn('isPluginServer',self.app)
        self.assertIn('isModdedServer',self.app)
        self.assertIn("serverTab==='plugins'",self.app)

    def test_install_requires_review_fingerprint_and_stopped_server(self):
        for term in ['confirmed_fingerprint','plan.fingerprint!=confirmed_fingerprint',
                     'ensure_stopped(&state,&server_id)','state.backup_lock.lock().await',
                     'state.processes.lock()', 'file_sha512(path)?!=existing.sha512']:
            self.assertIn(term,self.rust)
        self.assertIn("'resolve_plugin_install'",self.plugin_details)
        self.assertIn("'install_plugin'",self.plugin_details)
        self.assertIn('confirmedFingerprint:pluginPlan.fingerprint',self.plugin_details)
        self.assertIn('plugins.commit(scope,list,plan)',self.app)

    def test_official_cdn_no_redirects_checksum_limits_and_jar_manifest(self):
        for term in ['cdn.modrinth.com', 'Policy::none()', 'Sha512::new()', 'MAX_PLUGIN:u64=100_000_000',
                     'content_length()', 'if size>MAX_PLUGIN','plugin.yml','paper-plugin.yml','ZipArchive::new',
                     'valid_filename','is_symlink()']:
            self.assertIn(term,self.rust)

    def test_existing_files_never_overwritten_and_rollback(self):
        for term in ['fs::hard_link(&temp,&target)', 'fs::remove_file(&target)',
                     '.mobs-previous-', 'fs::rename(save,source)', 'Plugin filename conflict',
                     'Plugin plan changed']:
            self.assertIn(term,self.rust)

    def test_local_plugin_management_is_reversible(self):
        for term in ['.disabled', '.mobs-removed-', '"enable"', '"disable"', '"remove"',
                     'fs::hard_link(&source,&target)','fn list_installed_plugins(']:
            self.assertIn(term,self.rust)
        for term in ['pluginCheckUpdates','pluginEnabled','pluginDisabled','pluginRemoveConfirm','pluginUnmanaged']:
            self.assertIn(term,self.app)

    def test_dependency_caution_and_source_limits(self):
        self.assertIn('Required dependencies are NOT installed automatically',self.rust)
        self.assertIn('dependency_type=="required"',self.rust)
        self.assertIn('Only Modrinth is integrated',source('PATCH_NOTES_0.8.0-rc.3.md'))

    def test_sqlite_table_additive_and_metadata(self):
        schema=source('src-tauri/src/storage.rs')
        match=re.search(r'CREATE TABLE IF NOT EXISTS managed_plugins \((.*?)\);',schema,re.S)
        self.assertIsNotNone(match)
        with sqlite3.connect(':memory:') as db:
            db.execute('CREATE TABLE servers (id TEXT PRIMARY KEY, loader TEXT)')
            db.execute('INSERT INTO servers VALUES (?,?)',('server-old','paper'))
            db.execute('CREATE TABLE backups (id TEXT PRIMARY KEY)')
            db.execute('INSERT INTO backups VALUES (?)',('backup-old',))
            db.execute('CREATE TABLE IF NOT EXISTS managed_plugins ('+match.group(1)+')')
            db.execute('INSERT INTO managed_plugins VALUES (?,?,?,?,?,?)',('server-old','proj','version','1.0','plugin.jar','f'*128))
            self.assertEqual(db.execute('SELECT loader FROM servers').fetchone()[0],'paper')
            self.assertEqual(db.execute('SELECT id FROM backups').fetchone()[0],'backup-old')
            self.assertEqual(db.execute('SELECT version_number FROM managed_plugins').fetchone()[0],'1.0')

    def test_translation_keys_balanced(self):
        en=source('src/lib/i18n.ts').split('export type TranslationKey = keyof typeof en;')[0]
        tr=source('src/lib/i18n.ts').split('const tr: Record<TranslationKey,string> = {')[1]
        # Test only new rc.3 keys without disturbing legacy bilingual content.
        keys=set(re.findall(r'\b(plugin[A-Z][a-zA-Z]+):',en))
        self.assertGreaterEqual(len(keys),20)
        self.assertEqual(keys,set(re.findall(r'\b(plugin[A-Z][a-zA-Z]+):',tr)))
        for key in keys:self.assertIn("t('"+key+"')",self.app) if key!='pluginLead' else None

    def test_publication_still_manual(self):
        self.assertIn('DO NOT push',source('PATCH_NOTES_0.8.0-rc.3.md'))
        self.assertIn('NOT COMPLETED',source('docs/QA_RC3.md'))
        self.assertIn('DO NOT publish',source('PATCH_NOTES_0.8.0-rc.3.md'))

if __name__=='__main__': unittest.main()
