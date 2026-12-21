"""Command wiring for ST02-02 / ST02-14. See lifecycle_tests.rs for races."""
from pathlib import Path
import unittest

SRC = Path(__file__).resolve().parents[1] / "src-tauri" / "src"


class LifecycleContracts(unittest.TestCase):
    def test_commands_cannot_discard_exits(self):
        for name in ("metrics", "backups", "runtime"):
            with self.subTest(name=name):
                source = (SRC / f"{name}.rs").read_text(encoding="utf8")
                self.assertFalse(any(key in source for key in ("children.remove(", "processes.remove(")))

    def test_all_observers_share_exit_claim(self):
        runtime = (SRC / "runtime.rs").read_text(encoding="utf8")
        metrics = (SRC / "metrics.rs").read_text(encoding="utf8")
        self.assertEqual(metrics.count("observe_process("), 2)
        for entry in ("server_status", "watch_requested_stop", "watch_managed_process"):
            body = runtime.split("fn " + entry + "(", 1)[1].split("\n}", 1)[0]
            self.assertTrue("observe_process(" in body, entry)
        self.assertEqual(runtime.count("playit::on_server_exited("), 1)
        self.assertEqual(runtime.count("storage::record_exit_report("), 1)
        self.assertEqual(runtime.count("backups::on_clean_server_stop("), 1)

    def test_file_operations_keep_finalization_barrier(self):
        backups = (SRC / "backups.rs").read_text(encoding="utf8")
        self.assertTrue("allows_backup(" in backups)
        runtime = (SRC / "runtime.rs").read_text(encoding="utf8")
        for entry in ("start_server_impl", "delete_server", "restore_archived_server"):
            body = runtime.split("fn " + entry + "(", 1)[1].split("\n}", 1)[0]
            self.assertIn("ensure_idle(", body.split("backup_lock.try_lock()", 1)[1])
