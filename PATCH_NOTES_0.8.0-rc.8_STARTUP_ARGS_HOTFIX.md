# MOBS v0.8.0-rc.8 — Per-server startup arguments hotfix

- Added two fields under **Server → Configuration → Startup arguments** (TR: **Sunucu → Yapılandırma → Başlangıç argümanları**).
- Additional JVM flags are inserted **after managed -Xms/-Xmx and before -jar or Java @args.txt** (Forge/NeoForge compatible).
- Extra Minecraft/server flags are appended **after** the launcher; MOBS keeps `nogui` on supported Minecraft server types and does not add it to Velocity.
- Linux and Windows use the same argument tokenizer; quoted values with spaces work. No `.sh`, `.bat`, system shell, variable substitution, pipes or redirections are run. Supply flags only.
- Existing servers keep the old command when fields are empty. Changes are stored in local SQLite and require stopping the server; saving while running is blocked in backend and UI.
- Managed `-Xms`, `-Xmx`, `-jar`, classpath and main/module entrypoint flags cannot be overridden via the extra JVM field. Use the existing RAM configuration.
- Archive/restore preserves custom startup arguments. Unregister/removal deletes the associated preferences. Restoring a *world backup* to a new server uses default startup flags; it never automatically runs old custom executable settings.
- PRIVATE retains its standalone local testing features. No GitHub operations were performed.

## Verification

Run `npm install`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run tauri dev` on the target system. The ZIP sources are not prebuilt installers.
