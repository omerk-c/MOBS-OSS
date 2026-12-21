# MOBS v0.8.0-dev.5 — Playit automation & file search

**Status:** DEVELOPMENT SOURCE; Linux Tauri compilation, actual Minecraft/Playit lifecycle integration and Windows binary builds have NOT been verified in this authoring environment.

## Implemented

1. **Playit automation (Linux systemd)**: per-server automatic start on Minecraft server startup, opt-in automatic stop once MOBS observes the last managed server exit. Settings are local SQLite, default disabled, and require acknowledging the impact of a shared Playit service. Only detected `systemd-user` / `systemd-system` service modes run unattended. Manual control remains as before; unsupported CLI/Windows agents are not silently managed.
2. Auto-start is asynchronous and does not block Minecraft Java process startup; errors go to that server's bounded console history. Requires `online-mode=true` and a valid configured server port. MOBS does not create tunnels or verify remote reachability.
3. Auto-stop has extra guards: service must have been started by MOBS **in the same app session**, the last managed Java server must have exited, and the service's systemd `MainPID` must still match MOBS's remembered PID. Pre-existing service instances are never automatically stopped. Manual service controls relinquish ownership. Closing MOBS does not automatically shut down Playit.
4. Existing Playit binaries installed as `/usr/bin/playit` symlinks to a valid Playit executable are accepted by resolving the canonical path.
5. **File manager filename search**: recursive, case-insensitive name search under the selected server root (directories and files), symlink target traversal disabled, with limits of 150 returned matches, 12,000 scanned entries, and eight levels of subdirectories. Private `.mobs-` paths are excluded. Clicking a result navigates to/open it.
6. **Text find** in opened UTF-8 documents: Ctrl+F (Cmd+F on macOS), literal case-insensitive search, next/previous with Enter/Shift+Enter, match count, and textarea selection/scrolling. Read-only text files can be searched as well. Existing file-save safeguards and backups remain unchanged.
7. Updated English and Turkish translations, type definitions and stage documentation.

## Known limits and intentional behavior

- Auto-control is available only when a Linux systemd Playit unit already exists and its permissions allow the action. Windows and portable CLI remain **manual**. Auto-control check may take several seconds during agent discovery; Minecraft startup isn't blocked.
- Starting the agent does not prove a public Minecraft tunnel is reachable. Always configure and check the tunnel with the official playit dashboard. Don't turn off official authentication.
- Auto-stop may disrupt other tunnels because the service is shared. **Auto-stop is off by default** and should remain off when other apps use the same agent.
- Auto-stop is best-effort: the UI must keep polling server status while MOBS runs. MOBS closing does not auto-stop a service. Service identity is not persisted across app restarts.
- No scheduled automatic backups or modpack enhancements yet; these are v0.8.0-dev.6 and v0.8.0-dev.7 respectively.
- The file-name search is limited to protect the UI on huge Minecraft worlds. Search results may be partial; no content search across unopened files is included.
- No runtime-verified Rust/Tauri or OS integration test in this environment. Source tests are limited and do **not** prove compilation.

## Local validation commands (Linux)

```bash
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

### Suggested manual QA

1. Launch server with auto-start disabled; Playit must not be touched.
2. Configure official tunnel, enable `online-mode=true`, acknowledge shared service control, enable auto-start; start Minecraft server and check that `playit.service` becomes active. Confirm the public tunnel separately through the official dashboard.
3. Start with a pre-existing active Playit service; MOBS must not claim or auto-stop it. Enable auto-stop only after understanding its global effects; stop Minecraft and check the service stops only if MOBS started this same PID.
4. Start a second managed server; stopping one must not stop Playit while another is still running. Stop/restart Playit outside MOBS and verify auto-stop skips it due to PID mismatch.
5. Search file names within nested config folders. Confirm symlinks and `.mobs-` private entries are excluded, and that results are limited.
6. Open `server.properties`, press Ctrl+F, find a key, use Enter/Shift+Enter and buttons; save the text file only when Minecraft is stopped and confirm its backup is created.
7. Windows: check file search and text Ctrl+F; auto Playit controls should be disabled with a clear explanation.
