# MOBS v0.8.0-rc.3 — Plugin Management

SOURCE CANDIDATE ONLY. DO NOT push to GitHub, tag, create releases, or publish until the user explicitly says **yayınla**.

## Scope
- New Plugins navigation tab and per-server Plugins tab for Paper, Spigot and Purpur.
- Modrinth search (`all_project_types:plugin`), server/platform, Minecraft version, category, sort and pagination (24 per page).
- Inspect version metadata, preview JAR and required dependencies before any installation.
- Compatibility: Spigot -> Spigot/Bukkit; Paper -> Paper/Spigot/Bukkit; Purpur -> Purpur/Paper/Spigot/Bukkit (declared compatibility only).
- Verified SHA-512, official Modrinth CDN only, no redirects, 100MB limit, JAR validation (`plugin.yml` / `paper-plugin.yml`), no symlinks or overwrite.
- Installation requires stopped server; re-check local file before committing. Managed updates keep previous JAR as `.mobs-previous-...` and attempt rollback on database errors.
- Installed plugins panel includes manually copied JARs, enable/disable and recoverable remove; Modrinth-managed versions support explicit update checks.
- New SQLite `managed_plugins` table, additive migration for existing MOBS databases.
- Separate from Fabric/Forge Mods and `.mrpack` installation; no server type migration.

## Known limits
- Only Modrinth is integrated in rc.3. Hangar, SpigotMC and external marketplace sources have NOT been integrated.
- Dependency names/IDs are shown as warnings; dependencies are NOT resolved automatically. This can make a plugin inoperable until dependencies are installed.
- Compatibility metadata alone cannot guarantee runtime compatibility or trustworthiness of third-party Java plugin code.
- Managed update detection depends on stored Modrinth metadata. Manually copied JARs can be toggled/removed but cannot be automatically updated.
- The process manager only knows about Minecraft server processes launched by MOBS; it cannot identify an independently launched Java process using the same directory.
- Rust/Cargo/Tauri builds and actual Linux/Windows functional tests are NOT RUN in this environment. Do not publish on the strength of static tests.

## User-side checks
1. `npm install` and `npm run build`.
2. `cargo check --manifest-path src-tauri/Cargo.toml`.
3. `cargo test --manifest-path src-tauri/Cargo.toml`.
4. `npm run tauri dev`.
5. Create stopped Paper/Purpur sandbox server. Verify catalog, filters, plugin selection and staged installation; verify SHA metadata, launch, update/rollback, enable/disable/remove, and that Forge/Fabric targets are blocked.
6. Test on Windows and Linux; verify backup/restore before publishing.

DO NOT push to GitHub and DO NOT publish without an explicit user request.
