# MOBS v0.3.0 development patch — 2026-11-09

This is **development source**, not a verified release.

## Changes
- Persistent SQLite archived-server table, list and restore commands; UI restore action.
- Existing server folders may never be overwritten by restore. Database + filesystem steps include rollback.
- `server.properties` save now preserves an original backup on both Windows and Linux and reports unreadable files rather than treating them as blank.
- Mod search quick presets and expanded Modrinth environment facets; match-server filtering, reset controls, and exact version compatibility on install buttons.
- Installed JAR hash verification in dependency plans; verified identical files are skipped on install, different files are rejected.
- `.mrpack` optional server files surfaced for explicit user selection; strict CDN/hash/path/overwrite rules retained.
- English/Turkish UI strings and new static tests; versions synchronized to 0.3.0.

## Not implemented
- Disabling official player identity verification (`online-mode=false`); default and protection remain.
- General CurseForge ZIP, HTML mod list import, automatic pack upgrades or profile management.
- Automatic dependency-conflict detection for arbitrary preexisting JARs without trusted metadata.

## Validation
- 18 Python static checks passed; TypeScript/TSX syntax parsed with global TypeScript.
- Rust compilation, actual UI typecheck/build, Tauri desktop startup, Forge/Fabric setup and live mod/modpack imports are **not verified**.
- No executables or installer packages produced.

## Required local checks
From the directory containing `package.json`:

```bash
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

Use a disposable server, not personal server data, for first-time testing.
