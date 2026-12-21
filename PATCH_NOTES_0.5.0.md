# MOBS v0.5.0 — Sync-folder backup bridge

**Development source, not a verified release.** Built on the v0.4.0 repaired source that the user confirmed compiled.

## Implemented

- Per-server local sync-folder settings (folder and automatic export toggle), persisted in a new SQLite `backup_mirror_policies` table. Previous data is retained by `CREATE TABLE IF NOT EXISTS` migration.
- Copy verified local backups into a user-chosen **Google Drive / Dropbox desktop sync subfolder** (or any local folder), manually or automatically after a scheduled or manual local backup. MOBS never handles third-party credentials. The cloud client's own software performs uploads.
- Recheck local SHA-256 before copying and the exported file after writing. Write into a unique temporary file, then publish with a no-replace `hard_link`. Existing files are never overwritten. Identical already-exported backups are reused.
- The app displays the last local export location or export error. Export failures do not delete the successfully created local backup; older local backups remain governed by their user-specified retention policy.
- Select an exported/downloaded MOBS ZIP, inspect its embedded metadata, entry limits and SHA-256, then restore it as a **new** registered server in the configured default server directory. No current server folder is overwritten; original ZIP is not modified.
- English/Turkish backup UI and source-level contracts; SQLite migration checked in an actual Python SQLite test.

## Not implemented

- Direct Google Drive / Dropbox API or OAuth connections, cloud-account login, cloud-side upload status or deletion, mobile background sync, cloud encryption, cross-device identity, playit.gg tunnel integration.
- ZIP files are **not encrypted**. They may include private world data, player metadata, server configuration, IP addresses or secrets. Only use cloud folders you trust.
- No cloud upload is assured by a local export success message. Check Google Drive/Dropbox client synchronization status separately.
- Auto-backups and exports operate **only while MOBS is open**, and backups skip running Minecraft servers.
- Destination volume must support hard links inside the chosen folder. Some cloud virtual drives/FUSE mounts may not; MOBS will report a local export error and keep the source ZIP intact.
- Exported ZIPs are not auto-pruned when local retained backups are deleted: manage cloud storage separately.

## Important: manual QA before real server data

Run `npm install`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run tauri dev`. Test against a disposable Fabric/Forge server first. Rust and full Tauri builds could not run in the authoring environment; static checks and TypeScript parsing are not a substitute.

Check: migration with old SQLite, multiple backups, automatic schedule while app open, destination with/without write permission, hardlink support, symlink refusal, moving sync folder, hash mismatch, already-existing identical/conflicting export, empty ZIP / malformed manifest, manual restore to a separate folder, and Windows/Linux path handling. Keep an independent offline copy of important worlds.
