"""Regression checks for E0596/E0597 reported when compiling dev.4 and dev.5.

These static checks complement but do not replace `cargo check` / `cargo test`.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
SOURCE = (ROOT / 'src-tauri/src/players.rs').read_text(encoding='utf-8')


class PlayerCompilationHotfixContracts(unittest.TestCase):
    def test_state_lock_guard_is_bound_before_tracking(self):
        handler = SOURCE.split('pub(crate) fn observe_server_output(', 1)[1].split('\nfn read_player_json', 1)[0]
        self.assertIn('let state = app.state::<AppState>();', handler)
        self.assertIn('let Ok(mut trackers) = state.player_tracking.lock() else { return; };', handler)
        self.assertNotIn('if let Ok(mut trackers) = state.player_tracking.lock()', handler)
        self.assertIn('tracker.snapshot = Some(snapshot);', handler)
        self.assertIn('tracker.request_at_ms = None;', handler)

    def test_mutable_child_try_wait_not_inside_match_guard(self):
        handler = SOURCE.split('pub fn get_player_overview(', 1)[1].split('\n/// Issue a throttled', 1)[0]
        self.assertIn('if let Some(child) = processes.get_mut(&server_id)', handler)
        self.assertIn('if child.try_wait().map_err(|e| e.to_string())?.is_none()', handler)
        self.assertNotRegex(handler, r'Some\(child\)\s+if\s+child\.try_wait\(')
        self.assertIn('(true, Some(child.session))', handler)
        self.assertIn('(false, None)', handler)

    def test_no_features_dropped_from_player_controls(self):
        for signature in ('pub fn request_player_list(', 'pub fn manage_player(',
                          'fn read_player_json(', 'fn whitelist_setting(',
                          'fn validated_command(', 'fn parse_list_response('):
            self.assertIn(signature, SOURCE)


if __name__ == '__main__':
    unittest.main()
