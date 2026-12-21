# MOBS v0.8.0-dev.5 — Rust compilation hotfix

This is an **updated dev.5 source archive**, with no new feature scope and no dependency upgrades. The application version remains `0.8.0-dev.5` so the existing dev.5 source and contract tests are consistent. Use this archive **instead of** the original dev.5 ZIP.

## Fixes confirmed by the user-provided Linux build logs

- `src-tauri/src/players.rs`, `observe_server_output`: fix `E0597` (borrowed `state` does not live long enough). Bind the `player_tracking` mutex guard with `let ... else` rather than evaluating `lock()` in an `if let` in the tail position of the function. This ensures the guard is released before the AppState reference.
- `src-tauri/src/players.rs`, `get_player_overview`: fix `E0596` (cannot mutably borrow `child` in a `match` pattern guard). Move the `Child::try_wait(&mut self)` call into an ordinary `if` within the `Some(child)` branch.
- Preserve all dev.5 features: player controls, Linux Playit automation, file manager filename search, text Ctrl+F, console and metrics.
- Add regression source checks under `tests/test_v080_dev5_compile_hotfix.py`.

## Validation

The attached logs show `npm run build` **succeeded** for both dev.4 and dev.5; both Rust errors were repeated in `cargo check`, `cargo test` and `tauri dev`.

Run the following in the newly extracted project folder on Linux:

```bash
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

**Limitations:** The source-editing environment lacks `cargo` and `rustc`, so this hotfix has not received a full Rust/Tauri compile. Python source contracts are not a substitute for the actual compilation. Windows has not been tested.

The optional `npm` warning about a blocked `esbuild` postinstall script in the supplied logs is *not* a compilation error: Vite successfully built in both runs. Treat it separately if it becomes a runtime or installation issue.
