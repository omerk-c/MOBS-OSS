# MOBS v0.4.0 — Server Import & Local Backups

**Development source; not a verified release.** Retains all v0.3.0 features.

## Added

- Three server removal modes: unregister only, reversible directory archive, or explicitly confirmed permanent deletion of the server directory. Permanent mode refuses running servers, symbolic-link roots, protected/home/app directories, nested managed servers and missing server markers. The deleted directory is first renamed so database failures can be rolled back. When removal fails partway, the remaining path is reported.
- Existing Fabric/Forge server folder detection and import. Launch JAR or Forge argument file candidates are revalidated on commit; versions must be confirmed by the user. Originals are neither copied nor modified.
- Local compressed ZIP backup with SHA-256 and metadata manifest, backed by SQLite backup records. Symlinks, unsafe paths and special filesystem nodes are rejected; 100 GB / 500k-file safety caps apply. Restore verifies checksum and manifest, creates a new sibling server folder, and refuses overwriting existing files.
- Persistent per-server automatic backup interval (disabled, 1/6/12/24 hours) and retention (1–30, defaults to 5). While MOBS is running, a scheduler checks every 60 seconds. Running servers are skipped. No resident OS background service.
- Synchronized file operations: start, delete, config save, mod modification, modpack import and backup/restore coordinate through a shared operation lock.
- English (default) and Turkish UI labels for the new flows, and a separate Backups page.

## Not yet included

- Google Drive/Dropbox/cloud sync, playit.gg, background backups when MOBS is closed, online backups while a Minecraft process is active, full generic Forge/Fabric/vanilla script detection, differential/incremental backup or automatic on-disk backup encryption.
- Rust/Tauri builds and live server filesystem operations have not been executed in the authoring environment.

## QA guidance

Test with throwaway directories first. Verify imports, restore from backups after unregistering, malformed ZIP rejection, schedule changes, retention, read-only directories, empty and nested server folders, symlink protection and Windows/Linux path handling. **Never test permanent deletion on an irreplaceable server.**
