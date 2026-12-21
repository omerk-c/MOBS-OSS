# MOBS v0.8.0-rc.8 — Kurtarma / recovery (Linux + Windows)

The Update Recovery Center lists and verifies backups: About → Update Recovery Center. It can create **manual SQLite/settings checkpoints** even in unsigned development builds. Verification is read-only and application/database restoration is manual. The directory is inside the user’s local MOBS data folder under `update-safety-backups/before-<version>-<uuid>/`.

**What is saved before an approved signed application update**

- Consistent MOBS SQLite `mobs.sqlite3` snapshot via `VACUUM INTO`, checked with `PRAGMA integrity_check` and SHA-256.
- `settings.json` (if present), SHA-256 checked.
- On Linux AppImage, the previous AppImage executable, SHA-256 checked and saved as `previous-mobs.AppImage`. If saving or verifying this fails, installation is blocked.
- `recovery.json` with the source/target version, timestamps and hashes. A snapshot appears only after this manifest is created.

**Not included:** Minecraft server directories, worlds, plugin or mod content, and backups stored elsewhere. Keep independent world backups. No update package is installed without explicit approval, trusted signing key and confirmed release.

## If the new MOBS release fails to launch

1. **Stop Minecraft servers** using their consoles, and exit all MOBS processes. Do not modify a running world or an open database.
2. In the backup folder for the matching version, verify the recorded snapshot in a known-good MOBS version’s Recovery Center, or independently check SHA-256 and SQLite integrity before relying on it. If MOBS cannot start, use a local file manager to inspect `recovery.json`.
3. **Linux AppImage**: move the malfunctioning AppImage somewhere safe, then **copy** (not move) the saved `previous-mobs.AppImage` to the original executable location. Check it has executable permission and that your desktop shortcut still references the correct path. Avoid running an outdated MOBS version against an already migrated live database.
4. **Windows NSIS**: the updater does not preserve a previous installer. Obtain a previously saved trusted installer with matching architecture and signature, and reinstall while MOBS is closed. Do not use an unsigned random download.
5. Only **if the database really needs reverting**: create another separate backup of the *current* MOBS data directory before doing anything. With **all** MOBS instances closed, preserve the live `mobs.sqlite3`, `mobs.sqlite3-wal` and `mobs.sqlite3-shm` (if present) as a set in a new backup directory. Copy the verified recovery `mobs.sqlite3` into the live location only after moving the old set out of the way; do not leave old WAL/SHM files next to the restored SQLite file. Restore `settings.json` only if necessary, preserving its current copy first.
6. Start MOBS only after confirming the app and database schema are compatible. Newer application changes or newer server registrations after the snapshot can be lost if metadata is manually reverted.

**Never blindly restore a database by overwriting one that is open.** rc.8 offers verified snapshots and manual recovery, **not** automatic rollback, cross-platform installer rollback or guaranteed database migration reversal.

## Test / release checklist

- Run `npm install`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run tauri dev` on Linux and Windows.
- Linux: run signed AppImage test, verify the old AppImage is saved before updating; ensure previous AppImage is executable and database integrity matches `recovery.json`.
- Windows: run signed NSIS test, confirm application restart/exit behavior; follow manual old installer recovery procedure.
- Test offline and GitHub timeout behavior, corrupted recovery checksum, app still running, active Minecraft server and insufficient disk space.
- Confirm the PRIVATE channel never installs public releases; do not merge its local offline-mode switch into the public source.
- DO NOT enable live installation or publish releases until the repository and signing keys are configured and end-to-end updater testing passes.

**Manual checkpoint behavior:** click **Create metadata checkpoint** (TR: **Veri yedeği oluştur**) to create a verified SQLite/settings recovery record; manual checkpoints do **not** copy Minecraft worlds or an old AppImage. Use the signed-update path to preserve the previous AppImage on Linux.
