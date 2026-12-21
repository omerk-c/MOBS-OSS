# rc.3 plugin QA checklist — NOT COMPLETED

- [ ] `npm run build`, `cargo check`, `cargo test` on Linux.
- [ ] `npm run tauri dev` on supported Linux desktop with WebKitGTK.
- [ ] Repeat on Windows x64 with WebView2.
- [ ] Paper/Spigot/Purpur creation and plugin compatibility filters.
- [ ] Modrinth search/popular category sorting, pagination and slow/unavailable API errors.
- [ ] Correct Minecraft version/loader filtering; block Fabric/Forge/Vanilla plugin targets.
- [ ] Plugin version review including dependencies, unsigned/no-hash files, invalid filenames.
- [ ] SHA-512, JAR descriptor and official CDN validation; redirects refused.
- [ ] Disabled plugin scan, enable/disable, recoverable remove, no symlink traversal.
- [ ] Managed plugin update preserves old version, rollback after error and stale-file detection.
- [ ] Detect if Java server launched outside MOBS using same directory: **NOT guaranteed**, test with caution.
- [ ] Full previous rc.1/rc.2 regression suite and backup/restore validation.

Do not publish until user explicitly requests it.
