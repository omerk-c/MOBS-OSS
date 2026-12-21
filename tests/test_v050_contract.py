"""Source-level contracts; not substitutes for Cargo and desktop integration tests."""
import re
import sqlite3
import tempfile
import unittest
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def read(relative):return (ROOT/relative).read_text(encoding='utf-8')

class V050Contracts(unittest.TestCase):
    def test_command_frontend_backend_contract(self):
        rust=read('src-tauri/src/lib.rs')
        app=read('src/App.tsx')
        fns=['get_mirror_policy','set_mirror_policy','export_backup','inspect_external_backup','restore_external_backup']
        for fn in fns:
            self.assertIn(f'backups::{fn}',rust)
            self.assertIn(f"'{fn}'",app)
        for field in ['serverId:','autoExport:','backupId:','filePath:','expectedSha256:','confirmName:']:
            self.assertIn(field,app)

    def test_mirror_is_local_verified_non_destructive(self):
        code=read('src-tauri/src/backups.rs')
        for required in ['validated_mirror_folder','copy_registered_backup','hard_link(&temp,&output)',
                         'sha256_file(&temp)?!=record.sha256','sha256_file(&source)?!=record.sha256',
                         'last_error','create_new(&temp)','external','safe_zip_name','extract_restore']:
            self.assertIn(required,code)
        self.assertNotIn('remove_dir_all(&destdir)',code)
        self.assertNotIn('reqwest::post(',code)

    def test_external_restore_never_overwrites_original(self):
        code=read('src-tauri/src/backups.rs')
        body=code.split('pub fn restore_external_backup(',1)[1].split('#[cfg(test)]',1)[0]
        for required in ['fs::create_dir(&stage)','extract_restore(&file,&stage,&original)',
                         'fs::rename(&stage,&final_dir)','symlink_metadata().is_ok()',
                         'confirm_name','expected_sha256','sha256_file(&file)?!=expected_sha256']:
            self.assertIn(required,body)
        self.assertNotIn('fs::remove_dir_all(&final_dir)',body)

    def test_language_keys_matched(self):
        i18n=read('src/lib/i18n.ts')
        en=i18n.split('const en = {',1)[1].split('} as const;',1)[0]
        tr=i18n.split('const tr: Record<TranslationKey,string> = {',1)[1].split('};',1)[0]
        # Strip quoted values so colons within translated sentences are not parsed as keys.
        string_literal=re.compile(r"'(?:\\.|[^'\\])*'|\"(?:\\.|[^\"\\])*\"")
        key=re.compile(r'(?<![\w])([A-Za-z]\w*):\s*')
        en_keys=set(key.findall(string_literal.sub("''",en)))
        tr_keys=set(key.findall(string_literal.sub("''",tr)))
        self.assertEqual(en_keys,tr_keys)
        for name in ['mirrorTitle','mirrorLead','mirrorAuto','mirrorError','mirrorExport',
                     'mirrorImportTitle','mirrorRestoreConfirm']:
            self.assertIn(name,en_keys)

    def test_sql_migration_compatible_with_existing_db(self):
        src=read('src-tauri/src/storage.rs')
        migration=src.split('db.execute_batch("',1)[1].split('").map_err',1)[0]
        # Perform a real SQLite migration on a v0.4-shaped schema, then re-apply it.
        with tempfile.TemporaryDirectory() as tmp:
            db=sqlite3.connect(str(Path(tmp)/'mobs.sqlite3'))
            db.executescript('CREATE TABLE servers (id TEXT PRIMARY KEY, name TEXT, folder TEXT);'
                             "INSERT INTO servers VALUES ('abc','Fixture','/tmp/fixture');")
            # Fresh table schema is incompatible with the fixture, but CREATE IF NOT EXISTS
            # must never modify existing tables or erase their rows.
            db.executescript(migration)
            db.executescript(migration)
            self.assertEqual(db.execute('SELECT id,name FROM servers').fetchone(),('abc','Fixture'))
            self.assertIn('backup_mirror_policies',
                          {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")})
            db.execute("INSERT INTO backup_mirror_policies(server_id,folder,auto_export) VALUES (?,?,?)",
                       ('abc','/tmp/Drive/MOBS',1))
            self.assertEqual(db.execute('SELECT auto_export FROM backup_mirror_policies').fetchone(),(1,))
            db.close()

if __name__=='__main__':unittest.main()
