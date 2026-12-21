"""ST02-01 integration boundaries. Rust tests exercise ZIP, SQLite and fake probes."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
def source(name):
    return (ROOT / "src-tauri" / "src" / (name + ".rs")).read_text(encoding="utf-8")

class ExternalJavaTests(unittest.TestCase):
    def test_manifest_path_discarded_before_preview_returns(self):
        inspect = source("backups").split("fn inspect_external(", 1)[1].split("pub fn inspect_external_backup", 1)[0]
        self.assertIn("s.java_path.clear()", inspect)
        self.assertLess(inspect.index("s.java_path.clear()"), inspect.index("source=Some(s)"))

    def test_selection_and_autostart_use_guarded_read_and_java_preflight(self):
        runtime = source("runtime")
        for name in ("server_java_compatibility", "start_server_impl"):
            body = runtime.split("async fn " + name + "(", 1)[1].split("\n}", 1)[0]
            self.assertLess(body.index("storage::get("), body.index("java::check_server("))
        self.assertIn("runtime::start_server(", source("server_autostart"))
        self.assertIn("server.java_path.trim().is_empty()", source("java"))

    def test_new_selection_required_in_ui(self):
        app = (ROOT / "src/App.tsx").read_text(encoding="utf-8")
        self.assertIn("t('javaSelectionRequired')", app)
        self.assertIn("!selected.java_path", app)
        self.assertEqual((ROOT / "src/lib/i18n.ts").read_text(encoding="utf-8").count("javaSelectionRequired:"), 2)
