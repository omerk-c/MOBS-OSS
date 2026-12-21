# MOBS v0.8.0-rc.4 — NeoForge + Quilt + warning fix

## Included
- **NeoForge:** official Maven metadata versions filtered to the exact Mojang Minecraft release family; stable/beta designation; verified SHA-256 installer downloaded only from official Maven host; `--installServer`; locate platform-specific `unix_args.txt` / `win_args.txt` and launch through existing Java argfile support. If the Maven SHA-256 cannot be fetched, installation fails closed.
- **Quilt:** official Quilt Meta v3 loader list for the selected game version; newest stable official installer URL and SHA-256 hash from Quilt's installer API; installer CLI with explicitly selected Minecraft and Quilt loader version; move fresh installation from temporary nested `server/` into newly staged server folder; launch with `quilt-server-launch.jar`.
- Both installers have an installation timeout, launch prerequisites, and staging isolation. Existing server directories aren't overwritten. Minecraft EULA is written only after the user confirms, as in prior releases.
- **Mods / Modpacks:** search/filter by `neoforge` and `quilt`, and list matching running-stopped targets. Local `.mrpack` dependency keys accept NeoForge `neoforge` and Quilt `quilt-loader`; the dependency version must match the selected server loader exactly, with conflicting loader keys rejected. Modrinth compatibility is based on project metadata, not inferred by assumed cross-loader compatibility.
- **Backups:** external ZIP restore permits the two new server types.
- **Warning:** remove unnecessary `mut` from the ZIP archive variable in `plugins.rs` reported by `cargo check`.
- Updated English/Turkish help texts and version metadata.

## Known limits
- **Not compiled with Rust/Cargo in the creation environment.** Static/source tests are not a substitute for a real Cargo build and Minecraft integration tests.
- NeoForge releases use multiple versioning conventions. Unsupported or unrecognized Minecraft version families are not guessed and return no builds.
- Quilt and NeoForge installer execution runs official downloaded third-party code: perform initial tests only in new empty server folders, ideally with backups available.
- For NeoForge 1.20.1, the historical transitional installer is not auto-selected; use Forge on 1.20.1 until separately implemented/tested.
- Some Quilt-compatible Fabric mods are not necessarily listed as Quilt-compatible by Modrinth; this release preserves strict metadata compatibility checks.
- Importing external existing servers remains Fabric/Forge only; no guessing launch commands for unfamiliar layouts.
- Velocity proxy integration is postponed to rc.5.

## Local QA checklist
1. `npm install && npm run build`
2. `cargo check --manifest-path src-tauri/Cargo.toml`
3. `cargo test --manifest-path src-tauri/Cargo.toml`
4. `npm run tauri dev`
5. Create a new empty NeoForge server using a matching stable official version; confirm argfile and basic start/stop.
6. Create a new empty Quilt server with a stable loader; confirm `quilt-server-launch.jar` and basic start/stop.
7. Verify Minecraft version mismatch is rejected and new loader filters work in Mods and Modpacks.
8. Back up and restore a new server **into a separate folder**; existing files must be preserved.
9. Confirm `cargo check` no longer prints `unused_mut` at `plugins.rs:236`.
10. Test actual Linux and Windows paths; **NOT COMPLETED** in this environment.

## Publication policy
**DO NOT push**, create a tag, or **DO NOT publish** a GitHub Release until the user explicitly requests “yayınla”.
