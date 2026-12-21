# MOBS 0.8.0-rc.5 — Per-server startup opt-in hotfix

- Added a separate per-server **MOBS açıldığında bu sunucuyu otomatik başlat** switch in server configuration, including Velocity.
- Existing servers default to **OFF**, no background launch until explicitly enabled.
- Preferences are stored in `server_launch_preferences` SQLite table (safe migration; no existing columns removed).
- MOBS application startup launches opted-in servers with the existing guarded `start_server` flow (Java/EULA/process/backup checks).
- Failed starts are written to the console history and stderr; no automatic restart loops.
- Deleted and archived servers lose their autostart preference. Restored servers default to off.
- This option **does not configure the OS login startup**. To start servers at OS login, arrange for MOBS to launch through KDE autostart or the corresponding OS setting.
- Same feature applied separately to official and PRIVATE variants; PRIVATE-only offline-mode behavior is not added to official.
- No GitHub actions, releases, tags or commits.
