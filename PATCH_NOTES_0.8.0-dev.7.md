# MOBS v0.8.0-dev.7 — Modrinth modpack installation

**Status:** Development source only. Full Rust/Tauri builds and real modpack installations must still be tested on Linux/Windows.

## What changed

- **Online Modrinth modpack discovery**: search the official Modrinth API for `project_type:modpack` results, or paste a Modrinth modpack project link/slug/ID.
- **Version list by target server**: a version is selectable only when Modrinth metadata declares support for the Minecraft version and Fabric/Forge loader. The exact loader *build/version* is also checked against the `.mrpack` index at review time; the server must already exist with that version.
- **Verified online pack preview**: download official Modrinth CDN `.mrpack` files into an app-owned cache, enforce 256 MB cap and SHA-512, reject remote redirects and untrusted URLs, then validate index, paths, ZIP entries, environment flags and safe server configuration overrides using the existing local parser.
- **Review before installation**: shows required/optional server JARs, safe config overrides, skipped files and **existing filename conflicts**. Conflicting existing files block the import (no overwrite); optional mods remain opt-in.
- **Install progress and rollback**: modpack download and per-file installation states are emitted on the existing Downloads event channel and shown in the Modpacks page. Staged SHA-512 verified JARs and supported config files are hard-linked into the stopped server only after approval; already-created files are removed on a failed commit.
- **Local `.mrpack` support retained**: still supports file chooser and the same review/commit path.
- All previous dev.5 and dev.6 features retained; no SQLite schema migration needed.
- **No GitHub commit or release** at this stage. Alpha preparation stays after dev.8 and rc.1.

## Use

1. Create/import a Minecraft Java server with **the matching exact Fabric or Forge loader version**, then **stop** it.
2. Open **Modpacks**, select the target server, then choose **From Modrinth** or **Local .mrpack**.
3. For Modrinth, search for the modpack or paste its `modrinth.com/modpack/` URL / project ID. Select a compatible version; choose **Inspect** to fetch and verify the `.mrpack`.
4. Review the mod list, server configuration files, optional mods and filename conflicts. **Back up first**. Click install only if you approve the changes and the target server remains stopped.
5. Track progress on Modpacks or Downloads. Restart your server after a successful import.

## Restrictions / safety

- **Minecraft Java, Fabric/Forge only**. Quilt, NeoForge, CurseForge ZIP, general ZIP, arbitrary HTML, arbitrary URL downloads and client-only mods are **not** installed by this path.
- For `.mrpack` referenced files, only standard server-side `mods/*.jar` with SHA-512 and approved Modrinth CDN sources are accepted. Config overrides are limited to safe text types inside `config/` and `defaultconfigs/` (max 1 MiB/file). Unknown archive content is skipped or rejected. Scripts/binaries from overrides are never executed.
- Mod files are limited to 100 MB each. Download archives are limited to 256 MB. ZIP extraction limits already apply.
- Existing files and existing server directories are never silently replaced. A filename collision is **not** a merge/update feature; use a separate fresh server or decide manually after backup.
- Metadata compatibility is **not** a guarantee that mods run together; mismatched loader build is rejected during preview.
- The app must be online to browse/download Modrinth packs. Previewed archives are cached locally (maximum 3 retained recent cached packs) until removed by the app's cache policy. The reviewed SHA-256 fingerprint is checked again before commit. Cache files are app-local, not installed into a server until approval.
- The existing server's loader and runtime are not upgraded/installed automatically. No migration of user worlds or restart automation. When unsupported required content exists, the importer refuses rather than partially installs it.

## QA results and open work

- Prior regression tests plus new dev.7 source contracts, UI parser checks and translation parity should be run with the provided test commands.
- **Full Rust `cargo check`, `cargo test`, Linux/Windows packaging and real Modrinth API tests were not executed in this authoring environment.** Do not treat this as release-ready without those steps.
- dev.8: Java compatibility check, crash detection and friendly error messages.
- rc.1: direct Minecraft Java Server List Ping replaces mcsrvstat.us dependency in "Get server information", plus real Linux/Windows integration tests and bug fixes.
