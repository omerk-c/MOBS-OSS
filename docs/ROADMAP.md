# MOBS roadmap (updated 2026-11-11)

- **Phase 0 — Foundation:** Tauri 2, Rust, React/TypeScript/Tailwind, SQLite, English/Turkish UI and Windows/Linux CI configurations **implemented as source; binary not verified**.
- **Phase 1 — Server management:** Mojang/Fabric/Forge runtime metadata; Java detection; basic Fabric/Forge installer; EULA check; process control, console, settings and `server.properties` **implemented in code**. Live download and smoke tests **not run**, so not released.
- **Phase 2 — Mods:** Modrinth search and single JAR downloads with SHA-512 **partial**; required dependencies deliberately blocked, version intersection and update resolution **pending**.
- **Phase 3 — Modpacks:** restricted local `.mrpack` plus Modrinth online search, version selection, SHA-512 verified archive caching, safe previews and rollback **implemented in source**; general ZIP/HTML import remains out of scope.
- **Phase 4 — QA and distribution:** syntax validation and initial static tests possible here; Windows/Linux CI exists, actual binaries and signed/reproducible distribution **pending**. Fetch full official license before publication.

Out of scope until explicitly requested: Docker, AI crash analysis, RCON/SSH, web admin, mobile, integrated client launcher, a public release without explicit user approval.


## v0.2.0 source update (not a verified release)

- Reversible server removal and English-default/Turkish language selection are implemented in source.
- Modrinth browse without a query/version, filters, and review-before-install required dependency plan are implemented in source.
- Restricted local `.mrpack` preview/import is implemented in source; arbitrary pack overrides, unsupported download domains, CurseForge ZIP and HTML lists remain out of scope.
- Real compilation, installer QA, modpack API testing, dependency handling on Windows/Linux, and complete official LICENSE retrieval remain publication blockers.

## v0.6.0 — external agent integration

- Separate official playit.gg agent control and server association in source, with EN/TR user interface and SQLite local notes.
- Actual tunnel creation, remote connectivity verification, direct OAuth/cloud APIs, and signed installers are NOT part of this source version.
- See docs/PLAYIT.md.

## v0.8.0 updated implementation order (2026-11-14)

- dev.1 console, dev.2 performance, dev.3 file manager: source features implemented; real device checks outstanding.
- dev.4 player management: implementation in source, real server and OS compilation tests outstanding.
- dev.5 Playit automation: implemented in source, opt-in Linux systemd only; per-server policy, global-agent safety, service PID ownership, plus filename and text search; real system checks pending.
- dev.6 automatic backup refinements: implemented in source; opt-in clean-stop backups, 15/30-minute intervals, persistent status/error/next attempt, history filtering/deletion and additive database migration. Full runtime testing pending.
- dev.7 modpack install enhancements: implemented in source; Modrinth pack search, project version browsing, exact loader/MC version check, SHA-512 verified online `.mrpack` cache, review-first install with visible conflicts and progress; live API/OS verification pending.
- dev.8 Java-version compatibility check with Mojang runtime metadata/cache, per-server Java selection, persistent unexpected-exit reports, localized guidance and technical details: implemented in source; full build and runtime verification pending.
- rc.1 integration/QA: direct Minecraft Java TCP status ping (no status proxy), SRV lookups, failure detail, and Mods-style Modpack catalog/filters/version pages **implemented in source**. Full Rust/Node builds, Linux and Windows integration tests and online API smoke tests **not yet completed**; do not publish without them and explicit user approval.
- rc.2 — official Vanilla/Paper/Purpur downloads, local Spigot BuildTools generation, 6-way server creation selector: implemented in source; live network/OS tests pending.
- rc.3 — Mods-style Modrinth plugin explorer, filters, Bukkit platform compatibility, verified JAR installs, manual dependency review, local plugin toggles and update checks: **implemented in source; unverified on actual OS / Minecraft servers**.
- rc.4 — NeoForge and Quilt official installer integration, loader/build matching, mods/modpacks filtering and external backup restore: implemented in source, pending OS checks.
- rc.5 — Velocity proxy creation, official stable builds, Java check, TOML backend routing panel and regression tests: implemented in source; live Linux/Windows, proxy forwarding, and full build QA pending.
- v0.8.0-alpha: source/release preparation only after release-candidate acceptance tests, license requirements, and the user explicitly says “yayınla”. No unattended repository write.
- Linux full-function target; Windows basic-function target; do not claim completed compatibility without real build/test.

- rc.5 — SOURCE candidate assembled; Rust/Tauri runtime and backend forwarding tests **NOT COMPLETED**; no publication without user approval.
- GitHub publication remains blocked until explicit user instruction **“yayınla”**.
