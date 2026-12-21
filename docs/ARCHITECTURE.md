# Architecture (current implementation)

The former Python / PySide6 proposal in the starter ZIP is **superseded** by the user's cross-platform requirement.

```
src/                  React + TypeScript + Tailwind (English default, Turkish locale)
src-tauri/src/
  model.rs            Serializable data models
  storage.rs          SQLite instance records + JSON settings
  versions.rs         Mojang, Fabric and Forge metadata + local cache
  java.rs             Java runtime discovery and version probing
  install.rs          Real Fabric/Forge file download and installation
  runtime.rs          Native Java process lifecycle, console events
  properties.rs       Configuration editor + backups
  mods.rs             Modrinth search and limited, hash-verified mod installation
  lib.rs              Tauri command registration / state
src-tauri/capabilities/default.json
.github/workflows/ci.yml
```

**Platform isolation:** Rust uses `cfg!(windows)` to select the correct Forge args manifest and uses `xdg-open` on Linux versus `explorer` on Windows. Java discovery uses `JAVA_HOME`, PATH, `/usr/lib/jvm` on Linux and Java program directories on Windows. All server paths are built via `PathBuf` rather than Linux-only strings. No shell-string invocation is used for downloads/Java commands.

**Security:** all server creation happens in new staging folders; EULA requires an explicit checkbox; downloaded content has a size cap; SHA-256 is verified when Forge publishes one; Modrinth jar downloads require a SHA-512 match; only approved HTTPS hosts accepted; configuration files are backed up before update. No telemetry or Microsoft account login.

**Constraints / unverified:** dependency resolution, archive imports, cancellation, automatic Java provision, bundled license text, tested installers and actual cross-platform packaging remain. This source must not be described as production ready. Runtime launch for older Forge distributions may require additional adaptation following real smoke tests.
