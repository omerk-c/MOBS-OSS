# MOBS v0.7.1 — compilation hotfix

Fixed three errors reported when compiling v0.7.0:

- **TypeScript TS6133**: removed unused `i` argument in `MENU.map` in `src/App.tsx`.
- **Rust E0382**: `ExecTarget` CLI fallback now clones the `executable` path before formatting its command strings in `src-tauri/src/playit.rs`.
- **Rust E0063**: added missing `playit_control` field in the `AppState` test fixture in `src-tauri/src/backups.rs`.

No existing databases, worlds, backups, or Playit settings are intentionally changed by this patch.

Verification in authoring environment:
- Source contract tests: see `tests/test_v071_compile_hotfix.py`.
- Rust compile/cargo test: not executable here because cargo is unavailable.
- Full npm build: not executable here because npm dependencies are not installed in this environment.

Run `npm install && npm run build && cargo check --manifest-path src-tauri/Cargo.toml && cargo test --manifest-path src-tauri/Cargo.toml` on your workstation before using the app.
