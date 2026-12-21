# MOBS rc.5 — File manager operations hotfix

Adds safe file/folder operations to **Server → Files** in both normal and PRIVATE rc.5 builds.

- Pick an item with its `•••` button; rename, copy, cut, paste into the current folder, or delete.
- Clicking a directory still opens it; editable text files still open in the editor.
- Binary files and `.jar` entries can now be selected for file operations without opening them as text.
- Copying into an occupied name creates a new `- copy` name, rather than overwriting.
- Moving or renaming never replaces an existing destination.
- Delete moves the item into MOBS application data under `file-trash/<server hash>/`. The exact recovery path is displayed on success. No automatic Restore button yet.
- Mutations require a stopped MOBS-managed server; paths are restricted to that server directory; symbolic links cannot be selected.
- Recursive copy rejects symlinks/private `.mobs-*` files, and limits copies to 30,000 entries / 2 GiB. Source is left unchanged if copying fails.
- Trash movement between separate filesystems can fail; in that case the original is preserved and an error is shown. Use a regular backup for cross-disk world migration.
- Official online-mode protection remains enabled and also applies when renaming/moving/copying into the root `server.properties` file. PRIVATE keeps its distinct local-only behavior.
- No Rust/Tauri build was run in this environment. Run `npm install && npm run tauri build` on the target machine; perform functional tests with a separate test server.
- Not published to GitHub.
