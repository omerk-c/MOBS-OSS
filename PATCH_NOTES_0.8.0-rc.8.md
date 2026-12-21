# MOBS v0.8.0-rc.8 — update recovery + compiler fixes

- Fixed Cargo `E0063` in `backups.rs`: test AppState now initializes `update_install_lock`.
- Fixed `unreachable_code` in `update_install.rs`: `app.restart()` diverges on Linux, with cfg-separated Windows return.
- Added read-only Update Recovery Center under About; verified SQLite integrity, SHA-256 file checks, created-at/source-target versions, and direct access to backup folder.
- Before installing any signed update, Linux AppImage builds preserve and SHA-256 verify a copy of the previous AppImage or **block** installation; Windows keeps SQLite/settings snapshots but requires a separately saved old signed installer for app downgrade.
- Recovery snapshots are stored in `update-safety-backups`, with an atomic metadata manifest and owner-only permissions on Unix.
- No automatic downgrades or live database restoration. See docs/UPDATE_RECOVERY_RC8.md.
- Normal and PRIVATE editions remain isolated; no GitHub changes.

**DO NOT push**, commit or publish to GitHub until the user explicitly requests “yayınla”.

- Added user-initiated SQLite/settings checkpoint creation, even when the signed updater is disabled.
