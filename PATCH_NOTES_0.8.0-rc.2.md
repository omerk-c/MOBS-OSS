# MOBS v0.8.0-rc.2 — server-software sources (NOT PUBLISHED)

## New in this candidate

- Server creation supports **Vanilla, Paper, Spigot, Purpur, Fabric and Forge**. Existing Fabric/Forge projects, storage format, EULA confirmation, Java-version preflight, and process management remain unchanged.
- Official **Mojang manifest** provides Vanilla server JAR URL and SHA-1 digest. No fallback to a different Minecraft version is allowed.
- **PaperMC Fill API v3** provides only STABLE builds and each download's trusted SHA-256 digest; the selected build is checked again before download.
- **Purpur Downloads API v2** provides selectable recent builds. Downloads only come from `api.purpurmc.org`, are size limited, and must have a valid Java JAR ZIP structure. The API's response is not claimed to provide a SHA-256.
- **SpigotMC BuildTools** runs locally to compile the explicitly selected Minecraft release. Git and a working Java/JDK are needed. MOBS never redistributes Spigot JAR files. The resulting JAR is moved into the new server directory; temporary compiler files are removed after a successful build. A failure leaves a recoverable staging folder and a bounded error log.
- Server installation download size is capped at 500 MB with 5-minute request timeout. URL hosts are allowlisted and disallowed redirects are rejected. Fresh online version/build metadata is required for installation.
- Existing Mod and Modpack installers remain Fabric/Forge-only. **The plugin catalog is planned for rc.3**, not part of rc.2. Existing-server import is still only Fabric/Forge in this candidate.
- External backup restore recognizes the four newly supported server types, in addition to Fabric/Forge.
- The create-server wizard has a grouped server-software selector and contextual English/Turkish provider notes.

## Test and release conditions

- Run `npm install`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `npm run tauri dev` on Linux. Test each of the four new installers using **empty server folders** and official compatible Minecraft versions before trusting existing data.
- Cross-platform Java and BuildTools handling **has not yet been demonstrated** on Windows; test explicitly.
- Source/parser/SQLite tests do not replace Rust compilation or real online installation tests.
- **DO NOT push, tag, or create a GitHub release.** Await an explicit user message requesting publication.

### Official metadata references

- Mojang: `https://piston-meta.mojang.com/mc/game/version_manifest_v2.json`
- Paper downloads: `https://docs.papermc.io/misc/downloads-service/`
- Purpur: `https://purpurmc.org/docs/purpur/`
- Spigot BuildTools: `https://www.spigotmc.org/wiki/buildtools/`
