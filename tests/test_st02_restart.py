from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
def read(p): return (ROOT / p).read_text(encoding='utf8')

class RestartContracts(unittest.TestCase):
    def test_frontend_delegates_lifecycle_to_backend(self):
        app = read('src/App.tsx')
        body = app.split('async function runServer(',1)[1].split('async function saveProps(',1)[0]
        self.assertNotIn('i<35', body)
        self.assertIn("'begin_server_restart'", app)
        self.assertIn("'complete_server_restart'", app)
        self.assertIn("'cancel_server_restart'", app)

    def test_registration_and_completion(self):
        lib = read('src-tauri/src/lib.rs')
        runtime = read('src-tauri/src/runtime.rs')
        for name in ('begin_server_restart','complete_server_restart','cancel_server_restart'):
            self.assertIn('runtime::'+name, lib)
        self.assertIn('state.restarts.record_exit(', runtime)
        self.assertIn('state.restarts.authorize_launch(', runtime)
        self.assertIn('with_owned_input(', runtime)
