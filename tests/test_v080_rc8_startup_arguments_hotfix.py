"""Regression checks for safe, per-server JVM and Minecraft startup arguments."""
from pathlib import Path
import re
import sqlite3
import unittest

ROOT=Path(__file__).resolve().parents[1]
def read(p):return (ROOT/p).read_text(encoding="utf-8")

class StartupArgumentsHotfix(unittest.TestCase):
    def test_tauri_commands_and_configuration_ui(self):
        lib=read("src-tauri/src/lib.rs")
        app=read("src/App.tsx")
        for key in ["mod launch_preferences;","launch_preferences::get_server_launch_arguments","launch_preferences::set_server_launch_arguments"]:
            self.assertIn(key,lib)
        for key in ["serverTab==='config'", "launchArgsJvm", "launchArgsServer", "launchArgsSave", "get_server_launch_arguments", "set_server_launch_arguments"]:
            self.assertIn(key,app)
        self.assertIn('disabled={busy||online[selected.id]',app)
        self.assertIn('serverId:selected.id,jvmArgs:launchArgsDraft.jvm_args,serverArgs:launchArgsDraft.server_args',app)

    def test_database_migration_keeps_old_schema_and_separate_preferences(self):
        storage=read("src-tauri/src/storage.rs")
        batch=re.search(r'db\.execute_batch\("(PRAGMA journal_mode=WAL;.*?)(?:"\)\.map_err)',storage,re.S)
        self.assertIsNotNone(batch)
        db=sqlite3.connect(":memory:")
        db.executescript(batch.group(1))
        db.execute("INSERT INTO servers VALUES (?,?,?,?,?,?,?,?,?,?)",("s","Server","/tmp/demo","1.21","fabric","1","java",2048,"jar","server.jar"))
        db.execute("INSERT INTO server_startup_arguments VALUES (?,?,?)",("s","-XX:+UseG1GC","--demo"))
        self.assertEqual(db.execute("SELECT jvm_args,server_args FROM server_startup_arguments WHERE server_id='s'").fetchone(),("-XX:+UseG1GC","--demo"))
        db.execute("INSERT INTO archived_startup_arguments SELECT * FROM server_startup_arguments WHERE server_id='s'")
        self.assertEqual(db.execute("SELECT jvm_args FROM archived_startup_arguments WHERE server_id='s'").fetchone(),("-XX:+UseG1GC",))
        self.assertIn('DELETE FROM server_startup_arguments WHERE server_id=?1',storage)
        self.assertIn('DELETE FROM archived_startup_arguments WHERE server_id=?1',storage)

    def test_quote_parser_prevents_shell_and_ram_conflicts(self):
        src=read("src-tauri/src/launch_preferences.rs")
        for frag in ["fn tokenize", "pub fn validated_tokens",'lower.starts_with("-xmx")', 'lower.starts_with("-xms")', 'lower=="-jar"', 'lower=="-cp"', 'quote.is_some()', 'state.processes.lock()', 'state.backup_lock.try_lock()', 'if result.len()>MAX_ARG_COUNT']:
            self.assertIn(frag,src)
        self.assertNotIn('Command::new(',src)
        self.assertIn('fn recognizes_quoted_flags_and_windows_paths()',src)
        self.assertIn('fn rejects_conflicting_java_entrypoint_and_memory_flags()',src)

    def test_java_argument_order_for_jar_and_java_argfiles(self):
        src=read("src-tauri/src/runtime.rs")
        self.assertLess(src.index('cmd.args(jvm_tokens)'),src.index('cmd.arg("-jar")'))
        self.assertLess(src.index('cmd.args(jvm_tokens)'),src.index('cmd.arg(format!("@{}",server.launch_target))'))
        self.assertLess(src.index('cmd.arg(format!("@{}",server.launch_target))'),src.index('cmd.args(server_tokens)'))
        self.assertIn('if server.loader!="velocity"&&!has_nogui',src)
        self.assertIn('storage::server_launch_arguments(&db,&id)',src)
        self.assertIn('fn neoforge_argument_file_and_velocity_preserve_their_launch_forms()',src)

    def test_original_official_private_channel_separation_preserved(self):
        private=(ROOT/'PRIVATE_LOCAL_TEST.md').exists()
        file_manager=read("src-tauri/src/file_manager.rs")
        if private:
            self.assertNotIn('MOBS requires online-mode=true for official Minecraft account verification',file_manager)
        else:
            self.assertIn('MOBS requires online-mode=true for official Minecraft account verification',file_manager)

if __name__=="__main__":unittest.main()
