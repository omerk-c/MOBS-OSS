"""ST02-06: production plugin ownership tested with controlled fake IPC."""
from pathlib import Path
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]


class PluginOwnershipRegression(unittest.TestCase):
    def test_plugin_controller_with_controlled_ipc(self):
        result = subprocess.run(
            ["node", str(ROOT / "tests" / "st02_plugin_ownership.test.cjs")],
            cwd=ROOT, capture_output=True, text=True, encoding="utf-8", timeout=30,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_app_uses_separate_owned_plugin_views(self):
        app = (ROOT / "src/App.tsx").read_text(encoding="utf-8")
        for token in (
            "useSyncExternalStore(plugins.subscribe,plugins.getSnapshot)",
            "useLayoutEffect(()=>plugins.activate(),[plugins])",
            "plugins.setDetail(", "plugins.selectTarget(", "plugins.manage(",
            "plugins.checkUpdates(", "plugins.review(", "plugins.reviewUpdate(",
            "plugins.commit(", "pluginView.detail.scope===detailsView.scope",
        ):
            self.assertIn(token, app)
        for token in (
            "setInstalledPlugins(", "setPluginTargetId(", "setPluginUpdates(",
            "setPluginPlan(", "call('manage_plugin'", "call('install_plugin'",
        ):
            self.assertNotIn(token, app)


if __name__ == "__main__":
    unittest.main()
