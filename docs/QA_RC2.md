# RC2 local validation matrix (unverified until run on a real machine)

| Scenario | Check |
|---|---|
| Frontend | `npm install && npm run build` (typecheck + Vite build) |
| Rust | `cargo check --manifest-path src-tauri/Cargo.toml` |
| Rust unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` |
| App | `npm run tauri dev` |
| Vanilla | Create stopped Java Edition Vanilla server, verify server.jar, Java preflight and first launch |
| Paper | Pick a Minecraft release with STABLE Paper build, verify build number/hash, first launch and plugins folder |
| Purpur | Pick a supported release/build, verify official JAR and first launch |
| Spigot | Install Git + JDK, create server via BuildTools, verify only generated server.jar and no temporary build workspace |
| Rejection | Try a version with no compatible Paper/Purpur build; do not automatically install another game version |
| Persistence | Restart MOBS, start/stop each new server type, inspect properties and create/restore backups |
| Regression | Fabric/Forge creation; Mods/Modpacks; Playit; crash reports; direct TCP status query |
| Windows | Run the above with a real JDK, Git, paths with spaces, and Windows-native permissions |

If any check fails, attach its exact compiler output and do **not** publish. Plugins UI is the **next rc.3 phase**.
