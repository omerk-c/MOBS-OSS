# MOBS v0.8.0-rc.1 — Compile Hotfix 1

**SOURCE CANDIDATE ONLY — NOT PUBLISHED / NOT PUSHED TO GITHUB.** GitHub publication requires explicit user approval.

Based on the complete rc.1 source, including the direct Minecraft Java TCP status panel, enhanced Modrinth modpack discovery, Java validation, crash detection and all previous functionality.

## Changes based on actual Linux compiler logs

1. **Rust E0061 — `src-tauri/src/runtime.rs`**: `watch_managed_process` takes `(AppHandle, String, u32)`. Pass the PID captured from `child.id()`. Drop the process-map lock after inserting the child, before emitting the start event or launching the watcher. This fixes the same error seen in both dev.8 and rc.1.
2. **Rust E0308 — `src-tauri/src/minecraft_ping.rs`**: return `result` after the `varint` encoding loop. The function signature returns `Vec<u8>`, not `()`.
3. **Rust parser error — `src-tauri/src/minecraft_ping.rs`**: non-ASCII `§` in a `br#"..."#` fixture is invalid. Keep the UTF-8 Minecraft MOTD as a raw **string** and convert using `.as_bytes()`; use `extend_from_slice` for the packet fixture.
4. Updated the outdated dev.8 source regression expectation for the 3-argument watcher call, and added dedicated hotfix regression tests to catch reintroductions.

The npm warnings about `esbuild` postinstall approval are not the reported build failure; both supplied `npm run build` logs succeeded.

## Verification / limits

- Run `python -m unittest discover -s tests -q` for source/SQLite/TS syntax regression contracts.
- The authoring environment has **no Rust/Cargo toolchain** or installed frontend npm dependencies. The compiler errors were corrected in source, but a complete `cargo check`/`cargo test` and Linux/Windows Tauri launch must be repeated on a configured machine. No Rust compilation success is claimed.
- This ZIP is **not a release**. Do not create a GitHub commit, tag or Release until the user explicitly says **"yayınla"**.

## Required test commands

```sh
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```
