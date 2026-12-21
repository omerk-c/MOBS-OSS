# MOBS v0.4.0 — Rust E0308 compile fix

- Fixed `src-tauri/src/runtime.rs` `delete_server`: hold the SQLite mutex guard and pass `&*db` to `storage::delete`, which expects `&Connection`.
- Acquire the database lock **before** staging the server directory for permanent deletion, preventing lock failures from leaving files renamed.
- Retained the best-effort directory rename rollback when the database deletion fails.
- No change to permanent-delete confirmation requirements.

## Verify on your computer

```sh
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

This environment does not provide Rust/Cargo, so a full Rust build has **not** been verified here. Do not try permanent deletion on a valuable world before testing with a disposable server.
