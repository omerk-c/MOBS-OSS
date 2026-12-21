# MOBS v0.8.0-dev.2 — Performance panel

This is **development source, not a verified binary release**.

## What changed

- Added `src-tauri/src/metrics.rs`, providing the `server_metrics` Tauri command.
- Samples **only the OS process PID** managed by MOBS for the selected, registered server. Checks `Child::try_wait()` before sampling and validates the same PID again after sampling. Metrics are not for the whole computer or every `java` process.
- Uses pinned `sysinfo 0.33.1` to refresh a single PID on Linux and Windows (Windows code path **not tested** on Windows). No shell, root, or elevated privileges needed for MOBS-owned processes.
- CPU usage is a *per-process sum across cores*, potentially over 100%. First CPU sample is shown as *Sampling…*; the next two-second sample provides usage.
- RAM is **process resident memory (RSS)** in MiB, **not** Minecraft's configured maximum Java heap or free host memory.
- Uptime is `sysinfo::Process::run_time`, not wall-clock time since opening the UI.
- Added the **Performance** tab with CPU, RAM, uptime, PID, and 30 point (~60 second) rolling CPU and RAM charts. Polling only runs while the tab is visible and cancels when changing tabs/servers.
- Retained v0.8.0-dev.1 console changes, backups, mod features, Playit settings and UI.
- Added bilingual EN/TR translations and static regression tests.

## Validation on a Linux workstation

```bash
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

Start a Minecraft server in MOBS > Servers, then click **Performance**. CPU displays *Sampling…* until the second measurement (~2 seconds); RAM, PID and uptime appear on the first successful sample. Stop the server, verify metrics reset. Restart it and verify a new PID/uptime are displayed. Test switching rapidly between servers and tabs; charts must not mix readings from different servers.

## Limitations / next steps

- No profiler, TPS/MSPT, JVM heap instrumentation, historical database or machine-wide CPU/RAM display.
- Sysinfo reports OS Java process RSS. Subprocesses or detached wrappers are not aggregated.
- MOBS cannot monitor server processes launched by another application or before MOBS was started.
- No actual native Rust or Windows build was run in the development environment. Linux and Windows real-device smoke tests are still required.
- Next: **v0.8.0-dev.3** secure file manager.
