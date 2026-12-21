# MOBS v0.8.0-dev.6 — Automatic backup reliability

**Status:** Development source. Based on the **dev.5 compile hotfix** (verified working by the project user). This package has not been compiled or executed in Tauri in the authoring environment. It is not a production-ready backup solution until actual Linux tests are completed.

## What changed

- **Optional clean-shutdown backup:** Backups → choose server → enable "Back up after a clean stop command" and save. On pressing MOBS's Stop button, MOBS sends `stop`, watches that specific Java child PID for its actual termination, and starts the backup only when it exits successfully. Crash, force-kill, and console-only stop commands do **not** trigger this path. A startup guard prevents relaunch from racing an unfinished stop backup.
- **Intervals:** Disabled / 15 min / 30 min / 1 h / 6 h / 12 h / daily. When an interval is enabled or changed, the timer starts from that moment instead of immediately backing up an older server. Scheduled runs happen in MOBS while it is open. Running servers are skipped; live Minecraft worlds are **never** copied. A skipped/failed attempt cannot trigger retries every minute: the next automatic interval is computed from the latest backup, attempt or schedule change.
- **Persistent automation status (SQLite):** Last attempt, last success, outcome, trigger, last error and next scheduled attempt. UI refreshes live from backup events and periodically while the Backups page is open. Errors appear as notifications. Policy/status records persist after MOBS restarts.
- **Backup history:** Selected-server filter, show all switch, ZIP size/date/file count/path, verified restore into a **new** server directory, and explicit-confirmation local ZIP deletion.
- **Retention:** Keep 1–30 latest registered local backups per server (default 5), applying pruning only after the new ZIP is committed. Optional Drive/Dropbox sync-folder copies are **local exports**, and are **not** automatically pruned or verified as uploaded remotely.
- **Migration:** Additive migration from the original dev.5 `backup_policies` table, preserving the existing interval and `keep_last`; clean-shutdown backup stays **off** until opted in. New `backup_run_status` table stores automation outcomes without changing existing backups or archive manifests.
- **Preserved:** Playit systemd automation, Players, file search/Ctrl+F, mods, modpacks, external backup preview/import, SHA-256 checks, ZIP traversal/symlink protection and no-overwrite restore.

## Limits and safeguards

- Every backup requires the original managed server to be fully **stopped**; it is unsafe to copy live world data without a coordinated save/freeze protocol.
- Clean-stop backup runs only while **MOBS stays open**, only after MOBS's Stop command and a successful exit. If another backup is holding the global lock, the clean-stop worker retries for up to 60 seconds, then reports a skipped/busy result. The stop watcher expires after 10 minutes.
- Do not shut MOBS down during an active backup. There is no progress bar for large archives yet. Sufficient free disk space is required; backup safety limits remain 100 GB and 500,000 files, and symbolic links/special nodes are refused.
- A restored backup is added as a **separate** managed server. It does not overwrite the original. SHA-256 verifies integrity versus MOBS's local record, not authenticity against a malicious administrator.
- Deleting a local ZIP is permanent; external copies in sync folders are unaffected.
- Windows/Linux runtime and Rust/Tauri compilation not verified in this environment. Source and SQLite tests cannot prove actual behavior.

## Suggested acceptance checks

```bash
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

1. Upgrade an actual **dev.5** MOBS user-data directory without deleting `mobs.sqlite3`. Confirm existing server records, backups and schedule settings survive. `backup_on_stop` defaults off.
2. Set 15-min schedule and verify Next Scheduled Attempt is in the future. With server running at that time, verify a single skipped attempt is shown and there is no every-minute retry.
3. Enable clean-stop backup, start Minecraft, press MOBS Stop, and wait for clean exit. Confirm a new local ZIP, history row, SHA-256 restore preview/restore as new server, and a success status. Start should be blocked while this backup is pending.
4. Crash or kill a server without pressing Stop; confirm **no** clean-stop backup. Stop from console is not tracked in this version. Ensure unexpected nonzero exit after Stop also does not trigger a clean-stop backup.
5. Create more ZIPs than retention. Confirm only the oldest registered **local** archives are pruned. Try manual delete with cancel/confirm. Confirm original files are never deleted.
6. Make the backup directory read-only or fill the disk; check visible error and controlled retry behavior. Test Linux first; repeat the applicable core tests on Windows.

## Roadmap follow-up — v0.8.0-rc.1

The existing **"Get server information"** / public status feature is unreliable when relying on **mcsrvstat.us**. At **rc.1**, replace its dependency on third-party status pages with a dedicated panel based on direct **Minecraft Java Edition Server List Ping (handshake + status request)**. Include DNS SRV resolution, bounded socket timeout, protocol/version parsing, player count, MOTD/description, error reporting, and local/public address handling. This is deferred to rc.1 by explicit project scope; it is **not** implemented in dev.6.
