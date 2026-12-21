# MOBS v0.8.0-dev.8 — Java compatibility, crash reports and readable errors

**Development source only — not a release or a verified desktop binary.**

## Java compatibility

- Minecraft server Java is rechecked before *each* launch, not just initial install.
- Minimum Java major version is obtained from the Mojang version manifest and per-version Java metadata over HTTPS; verified values are cached locally. The installer now writes the same cache.
- Offline fallback for known historical Minecraft 1.16–1.21 release families is clearly marked **historical**; unknown versions and snapshots require previously cached or live official metadata. An unknown required Java version blocks server start rather than guessing.
- Detects configured Java version and rejects missing or too-old Java. The result is shown per server with explanatory EN/TR labels. A recent Java version meets Mojang's minimum, but **this does not guarantee individual Forge/Fabric components support it**.
- Java executable path can be changed on a **stopped** server; the candidate must pass the compatibility check before its path is saved. Concurrent server startup revalidates the stored configuration.

## Unexpected exits

- A dedicated background process watcher polls every running Java child even if the Servers tab is not open. The existing stop watcher and clean-stop automatic backups remain intact.
- MOBS distinguishes an acknowledged graceful stop for the current PID from unexpected exits. Nonzero exit or termination without a MOBS stop is reported; normal MOBS-initiated stops do not create crash alerts.
- Stores each server's last unacknowledged unexpected exit (`PID`, `exit_code`, time, bounded reason category) in a new SQLite table. It survives reopening MOBS; a Dismiss button deletes the report.
- Recognizes possible OOM, port conflicts, Java class version mismatch and permission errors from recent console lines. These are diagnostic **hints, not definitive root-cause identification**. Raw logs remain in the console only while MOBS is open.
- Notification setting is respected. Server page still displays a persisted report when toast notifications are disabled.

## Human-readable error messages

- Centralized English/Turkish explanations and suggested actions for missing/incompatible/unknown Java, EULA, missing startup file, port conflicts, permissions, backups/files busy, database busy, already-running servers and network failures.
- Technical error strings are available in a collapsible **Technical details** section. Other backend errors use a generic explanation and keep raw details visible on demand.

## Persistence and compatibility

- `server_exit_reports` SQLite table is added using `CREATE TABLE IF NOT EXISTS`, preserving existing servers, backups and Playit settings.
- Last-report rows are removed when a server is unregistered or archived. The new table stores no raw console data.
- No GitHub writes or release publishing in dev.8.

## Checks and limits

- Source regression tests and SQLite schema/upsert smoke tests, TS syntax parse, EN/TR translation-key parity and ZIP CRC performed in the authoring environment.
- Full Rust `cargo check`/`cargo test` could not run (Rust toolchain unavailable). `npm install` timed out in the environment, so **full TypeScript typecheck, Vite build and Tauri runtime are NOT verified**. The user must run them locally.
- OS process exits, network Mojang queries, actual Java/Forge behavior, notification timing, Windows platform and full integration remain for `rc.1` QA.
- `rc.1` also replaces the unreliable mcsrvstat.us-based “Get server information” with a direct Minecraft Java Server List Ping panel, as requested.
