# MOBS v0.8.0-dev.3 — Managed server file browser

Development source package, **not** a verified desktop binary.

## Added

- **Servers → Files** tab, common Tauri interface for Linux and Windows.
- List subfolders and files inside the registered Minecraft server folder, navigate up, refresh.
- Open known UTF-8 text formats (`.properties`, `.json`, `.toml`, `.yml`, `.yaml`, `.cfg`, `.conf`, `.ini`, `.txt`, `.md`, `.mcfunction`, `.json5`, `.log`), max 1 MiB; logs are read-only.
- Edit existing text files and save while the managed server is stopped.
- SHA-256 revision check before saving: refuse overwriting a file that changed since opening.
- A separate backup of each edited file's previous contents is created in the local MOBS data folder under `file-edit-backups/` before replacement.
- Temp-file staging plus syncing and rename. If saving fails, the original file is not intentionally deleted; inspect the returned error and backup path.
- Reject absolute paths, `..` traversal, symbolic links in the selected file/directory path, oversized or binary files, and MOBS private temporary names.
- No file creation, upload, delete, bulk edits, executable editing, or editing while the Minecraft server process is running in this development version.

## Notes

- Maximum 500 entries per folder; folder listing is intentionally bounded.
- The original v0.7.1 Playit functionality, v0.8.0-dev.1 console, and v0.8.0-dev.2 performance panel are retained.
- The file editor cannot be used to save `online-mode=false` in `server.properties`.
- Only local managed server paths are accepted. OS-level permissions still apply; don't run MOBS as root/administrator.
- Avoid editing server files externally at the same time as saving in MOBS; this version checks file hashes to detect common conflicts but does not offer adversarial filesystem race guarantees.
- Unsaved changes are confirmed when navigating within Files, switching server tabs, using the main navigation or selecting another server. Closing the application can still discard an unsaved draft.

## Validation

Run `python3 -m unittest discover -s tests -p 'test_*.py'`, `npm install`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` on a Linux machine. Windows is designed for the same API but has not received a native runtime test.
