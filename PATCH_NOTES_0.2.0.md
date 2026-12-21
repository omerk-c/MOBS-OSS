# MOBS v0.2.0 — source changes from v0.1.2

- `runtime.rs`, `storage.rs`, `App.tsx`: reversible server removal with confirmation.
- `model.rs`, `storage.rs`, `src/lib/i18n.ts`, `App.tsx`: English default plus Turkish selection/persistence.
- `mods.rs`, `App.tsx`: Modrinth recommendations, filters, search without version, required-dependency review and safe mod installation.
- `modpacks.rs`, `App.tsx`: bounded local .mrpack preview/import for the supported server subset.
- `lib.rs`, capabilities, package/Cargo manifests: register commands and Tauri native file-dialog plugin.
- `tests/test_v020_integration_contract.py`: static checks for integration and safety contracts.

**No Windows/Linux binary is included.** See `docs/DEVELOPMENT_REPORT.md` for unverified builds and deliberate feature limitations.
