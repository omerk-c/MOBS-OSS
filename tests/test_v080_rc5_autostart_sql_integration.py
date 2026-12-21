"""SQLite integration: execute SQL extracted from the actual Rust storage source."""
import re
import sqlite3
import unittest
from pathlib import Path
S=(Path(__file__).resolve().parents[1]/'src-tauri/src/storage.rs').read_text(encoding='utf8')
def extract(pattern):
    match=re.search(pattern,S,re.S)
    if not match: raise AssertionError('Missing expected SQL in Rust storage source: '+pattern)
    return match.group(1)
DDL=extract(r'db\.execute_batch\("(PRAGMA journal_mode=WAL;.*?CREATE TABLE IF NOT EXISTS backup_mirror_policies.*?)"\)\.map_err')
UPSERT=extract(r'db\.execute\("(INSERT INTO server_launch_preferences \(server_id,auto_start\).*?auto_start=excluded\.auto_start)"')
SELECT=extract(r'db\.prepare\("(SELECT p\.server_id FROM server_launch_preferences p JOIN servers s.*?ORDER BY s\.name COLLATE NOCASE,s\.id)"')
GET=extract(r'db\.query_row\("(SELECT auto_start FROM server_launch_preferences WHERE server_id=\?1)"')
def create_db():
    conn=sqlite3.connect(':memory:')
    conn.executescript(DDL)
    return conn
def server(db,id,name):
    db.execute('INSERT INTO servers VALUES (?,?,?,?,?,?,?,?,?,?)',(id,name,'/tmp/auto-'+id,'1.21','paper','1.21','java',2048,'jar','server.jar'))
class AutostartSQLIntegration(unittest.TestCase):
    def test_legacy_server_database_migrates_without_deletion(self):
        db=sqlite3.connect(':memory:')
        db.execute('CREATE TABLE servers (id TEXT PRIMARY KEY, name TEXT NOT NULL, folder TEXT NOT NULL UNIQUE, game_version TEXT NOT NULL, loader TEXT NOT NULL, loader_version TEXT NOT NULL, java_path TEXT NOT NULL, memory_mb INTEGER NOT NULL, launch_kind TEXT NOT NULL, launch_target TEXT NOT NULL)')
        server(db,'legacy','Legacy')
        db.executescript(DDL)
        self.assertEqual(db.execute('SELECT name FROM servers WHERE id=?',('legacy',)).fetchone(),('Legacy',))
        self.assertIsNone(db.execute(GET,('legacy',)).fetchone())
        self.assertEqual(db.execute(SELECT).fetchall(),[])
    def test_preferences_persist_per_server_and_sort(self):
        db=create_db();server(db,'a','Zulu');server(db,'b','Alpha');server(db,'c','Hidden')
        db.execute(UPSERT,('a',1));db.execute(UPSERT,('b',1));db.execute(UPSERT,('c',0))
        self.assertEqual(db.execute(SELECT).fetchall(),[('b',),('a',)])
        self.assertEqual(db.execute(GET,('a',)).fetchone(),(1,))
        db.execute(UPSERT,('a',0))
        self.assertEqual(db.execute(SELECT).fetchall(),[('b',)])
    def test_orphaned_preference_never_launches(self):
        db=create_db();server(db,'live','Active')
        db.execute(UPSERT,('live',1));db.execute(UPSERT,('old',1))
        self.assertEqual(db.execute(SELECT).fetchall(),[('live',)])
