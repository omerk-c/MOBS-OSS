# MOBS v0.8.0-dev.1 — Advanced console foundation

Development source package based on v0.7.1. **Not a verified Windows or Linux desktop build.**

## Implemented

- A per-server, in-memory ring buffer holds at most **2,000 console lines**. Individual lines are limited to **16,384 Unicode characters** when retained.
- Tauri `get_console_history` restores recent lines when opening or switching to a server; `clear_console_history` empties that server's in-memory buffer.
- All emitted console lines carry a monotonic sequence number and timestamp; the React UI merges event and history streams without duplicate entries.
- Console search, output/issue filters, auto-scroll toggle (disabled when scrolling up), and line counts.
- Up/Down arrow command recall for the **last 30 commands in the open app**, stored in frontend memory only.
- Server process start and observed exit events appear as system messages.
- Existing Playit, backups, mod management and Fabric/Forge installation flows retained without planned behavior changes.
- Rust code relies on standard process pipes, so the console implementation is intended for Linux and Windows. Windows runtime remains **untested**.

## Deliberate limits

- This is **dev.1 (console)**, not the completed v0.8.0 release. Performance monitoring and file manager are next: **dev.2 / dev.3**.
- Console output remains session-only; closing MOBS clears history. It is not a disk log viewer.
- MOBS must be open to manage the Java child process. The UI still displays only processes started by this instance.
- No Windows binaries, Linux installers, or compiled artifacts are bundled.
- Native `cargo check`, `cargo test`, and npm/TypeScript builds were not run in the authoring environment (Rust missing; npm dependency install timed out). Standard-library Python contract tests and TS parser checks have run.

## Validate on a Linux PC

```bash
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

1. Start a server and verify stdout/stderr and a system startup line show.
2. Switch to a different tab and back. Verify recent history reloads without duplicates.
3. Search, select Issues, Stdout, Stderr, and scroll upward. New events should not forcibly jump the view.
4. Send `list`, use ↑ to recall it, and confirm command delivery.
5. Clear one server's history; verify other servers' console buffers are unaffected.
6. Stop the server and observe its process exit message.

Run the same commands and basic smoke tests on Windows when available. Open issues for any platform differences; do not claim Windows support verified by the Linux tests.
