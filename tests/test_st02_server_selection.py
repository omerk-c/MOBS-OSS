"""ST02-05: exercise the production TypeScript ownership logic using fake IPC."""
from pathlib import Path
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]


class ServerSelectionRegression(unittest.TestCase):
    def test_owned_selection_with_controlled_ipc(self):
        result = subprocess.run(
            ["node", str(ROOT / "tests" / "st02_server_selection.test.cjs")],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_app_connects_every_selection_and_mod_refresh_to_owner(self):
        app = (ROOT / "src/App.tsx").read_text(encoding="utf-8")
        self.assertIn("useSyncExternalStore(details.subscribe,details.getSnapshot)", app)
        self.assertIn("useLayoutEffect(()=>details.activate(),[details])", app)
        self.assertIn("details.select(", app)
        self.assertIn("details.save(", app)
        self.assertIn("details.remove(", app)
        self.assertIn("details.refreshModsFor(modTarget.id)", app)
        self.assertIn("details.refreshModsFor(packTargetId)", app)
        self.assertNotIn("setSelectedId(", app)
        self.assertNotIn("setInstalled(", app)
        self.assertNotIn("setPropValues(", app)
        self.assertNotIn("setPropInitial(", app)
        self.assertNotIn("call('write_properties'", app)
        self.assertNotIn("call('remove_mod'", app)
        lang = (ROOT / "src/lib/i18n.ts").read_text(encoding="utf-8")
        for key in ("propertiesUnsaved", "serverDetailsLoading", "serverDetailsLoadFailed", "serverDetailsRetry"):
            self.assertEqual(lang.count(key + ":"), 2, key)


if __name__ == "__main__":
    unittest.main()
