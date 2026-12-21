# MOBS v0.8.0-rc.6 — Rust compile hotfix

This maintenance package fixes two build errors in the rc.6 update-discovery implementation:

1. `check_for_updates` now returns `Result<UpdateCheck, String>`, as required by Tauri 2 for async commands borrowing `State<'_, AppState>`. The successful return is `Ok(report)`; the JSON received by the frontend is unchanged.
2. The backup unit-test `AppState` fixture initializes `last_update_check` to `Mutex::new(None)`.

No Minecraft server data, schema, settings, plugin/mod lists, or save files are modified. This fix does not enable installing updates. The PRIVATE build keeps its independent offline-mode behavior and does not poll the public update channel.

Validation: run `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run build`, and `npm run tauri dev` on a machine with the Rust/Tauri toolchain. The packaging environment may not include Cargo.
