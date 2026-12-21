# MOBS v0.8.0-dev.4 — Oyuncu yönetimi / Player management

**Development source only.** Linux is the primary test target; Windows uses the same Tauri/Rust process and file APIs but has not been validated on a Windows machine. Native Cargo + npm builds could not be completed in this environment.

## Added

- **Servers → Players:** per-server live player list requested from the managed Java server's `list` console command. The displayed count is only trusted when the response matches the supported vanilla format; unsupported modded/localized formats show an *unknown/pending* state, never a fabricated player list.
- Read-only inspection of the selected server's `whitelist.json`, `ops.json` and its `white-list` setting in `server.properties`, with regular-file, symbolic-link and 512 KiB size checks. Missing files show empty lists.
- Commands via validated Java console stdin: `whitelist add/remove`, `whitelist on/off`, `op`, `deop`, `kick`.
- Minecraft usernames limited to 3–16 ASCII letters, digits or underscores; enum allowlists command actions to prevent console injection. Extra UI/backend confirmation for OP grants, kicks and whitelist disabling.
- Process PID-bound, expiring online snapshots prevent accidentally displaying a different/restarted Java process's players. Throttled list requests and 10-second requery; 3-second UI state refresh.
- EN/TR localization for all player controls. Existing console, metrics, files, modpacks and Playit integration retained.
- Removed duplicate TypeScript file-manager interface declarations left in dev.3.

## Important limitations

- Only servers **launched and controlled by MOBS** can receive player commands. Externally running servers require separate RCON/remote management (not included).
- Online snapshots rely on Minecraft's standard English console response. Some modded/localized servers may not be recognized.
- The `whitelist.json` and `ops.json` cards are read-only snapshots of files on disk; Minecraft may save them later than the command response.
- Commands require a running server; no offline modification of player files is performed.
- This is not a tested binary release; run full platform compilation and real-server command tests before relying on it.

## Manual Linux verification

1. Run `npm install && npm run build` and `cargo check --manifest-path src-tauri/Cargo.toml` in the project root; then `cargo test --manifest-path src-tauri/Cargo.toml`.
2. Run `npm run tauri dev`; start a temporary Minecraft server, select **Servers → Players**, then inspect the live list and OP/whitelist cards.
3. Test `whitelist add <TestName>` and `whitelist remove <TestName>` with an account you control. Confirm the cards update and that console output contains the server's response.
4. Test OP grant confirmation and revoke using an authorized test account, and disable/enable whitelist only on a private temporary test server.
5. Stop/restart the Java server: its old online list must disappear. Switch between multiple managed servers: lists must remain isolated.
6. Test with an offline server and a missing `whitelist.json`, then with symlinks in a separate temporary test folder.
7. On Windows x64, repeat compilation and basic UI/console tests; list as **untested** until a Windows run is completed.

## Next development stages

1. `v0.8.0-dev.5`: Playit automation linked to Minecraft process lifecycle (opt-in and accounting for a shared global agent).
2. `v0.8.0-dev.6`: improve scheduled backup experience, retention and recovery checks (basic stopped-server scheduling already exists).
3. `v0.8.0-dev.7`: improve modpack installation. Existing MOBS already imports a restricted local Modrinth `.mrpack` subset; enhance compatibility, pack validation and preview instead of replacing the safe existing importer. CurseForge support requires separate validation and terms/licensing review.
4. Release candidate: Linux integration tests, Windows basic validation, bug fixes.
