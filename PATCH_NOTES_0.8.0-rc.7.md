# MOBS v0.8.0-rc.7 — Signed updater foundation (PUBLIC)

- rc.6 splash and GitHub discovery remain. rc.7 adds a confirmation dialog and a native **Tauri 2 updater** for authenticated packages.
- Install is OFF by default: builds must embed a trusted minisign public key and an explicitly configured repository. No unsigned, arbitrary-URL or development-binary installation is allowed.
- Before install, verify a fresh release, match the requested tag and version, stop all MOBS-managed servers, acquire an update/file lock, verify downloaded package signature, save a SQLite `VACUUM INTO` copy and `settings.json`.
- Java servers, world folders, modpacks and plugins are **not** modified. Minecraft server software updates are separate operations.
- PRIVATE builds **never** self-update from the public channel and preserve the private localhost offline toggle. Its update flow is manual-only.
- The prior AppImage is the emergency rollback until automatic rollback can be properly tested. DB/schema rollback is not yet guaranteed across versions. Keep an extra world backup.
- Signed install cannot yet be exercised without a real, separately signed release and real Linux/Windows packaging tests; **do not treat the feature as production-proven**.
- DO NOT push, publish, tag, release or upload to GitHub until the user explicitly says “yayınla”.
