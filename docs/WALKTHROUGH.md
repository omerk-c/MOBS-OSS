# Development and user walkthrough (updated)

1. Install Node.js 22, Rust stable, Tauri 2 OS prerequisites and Java runtime. For Windows and Linux run `npm install`, `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml`, then `npm run tauri dev`. See root README.
2. From **Sunucu Oluştur** enter a new server name and base directory, select Minecraft version, loader, loader version, Java executable and RAM. The application checks the official metadata at runtime.
3. Review the Minecraft EULA and accept explicitly. Choose **Kurulumu Başlat**. The installer downloads into a new staging directory; failed folders are left for recovery rather than overwriting data.
4. From **Sunucular** choose the instance and press **Başlat**. Server stdout and stderr appear in the console; enter supported server commands; **Durdur** sends the graceful stop request.
5. Edit `server.properties` from **Sunucu Ayarları**. Existing comments and unrelated entries are retained where possible, and a backup is created before saving. Official identity verification remains enabled by default; this build doesn't offer disabling it.
6. Search Modrinth under **Modlar**. Only versions matching the selected game and loader can be chosen. JAR hashes are verified; versions requiring unresolved dependencies remain blocked.
7. **Mod Paketleri** is explicitly marked unimplemented. No installer/package binary has been validated in this environment.
