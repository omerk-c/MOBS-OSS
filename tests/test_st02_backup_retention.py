"""ST02-04 regression: execute the application's actual SQLite DDL and sort query."""
import re
import sqlite3
import unittest
from pathlib import Path

STORAGE = (Path(__file__).resolve().parents[1] / "src-tauri/src/storage.rs").read_text()


class BackupRetentionTests(unittest.TestCase):
    def test_same_second_order_is_not_uuid_order(self):
        ddl = re.search(r'db\.execute_batch\("(.*?)"\)\.map_err', STORAGE, re.S).group(1)
        query = re.search(r'pub fn backups\(.*?db\.prepare\("(SELECT .*?)"\)', STORAGE, re.S).group(1)
        for ids in (("z-old", "a-new", "m-newest"), ("a-old", "m-new", "z-newest")):
            with self.subTest(ids=ids), sqlite3.connect(":memory:") as db:
                db.executescript(ddl)
                for uid in ids:
                    db.execute(
                        "INSERT INTO backups (id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256,server_json) VALUES (?,?,?,?,?,?,?,?,?)",
                        (uid, "server", "Fixture", 123456, uid + ".zip", 10, 1, "a" * 64, "{}"),
                    )
                self.assertEqual([r[0] for r in db.execute(query)], list(reversed(ids)))


if __name__ == "__main__":
    unittest.main()
