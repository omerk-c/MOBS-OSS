# MOBS v0.8.0-rc.5 — Velocity proxy + regression checks

**SOURCE ONLY. NOT RELEASED. DO NOT push, tag, or publish without the user saying “yayınla”.**

## Implemented in source

1. Create Velocity as a dedicated proxy type (not a Minecraft world) with a separate version selector and an official PaperMC Fill API v3 **STABLE** build selector. Enforce published release/build availability, official HTTPS origins, SHA-256 integrity, JAR structure and isolated staging. Java 4.x => 25+, Java 3.x => 21+ as a conservative policy.
2. Launch `velocity.jar` without `nogui`; stop via `shutdown`, handle console shutdown as intentional, preserve crash diagnostics, and avoid generating game-server EULA or `server.properties` files.
3. Add a dedicated Proxy tab to view the `velocity.toml` bind/forwarding mode and edit backend `[servers]` entries plus `try` order. Validate host:port, duplicate names, server-stopped state and optimistic SHA-256 fingerprint. Update with a temporary file and atomic replacement on Linux; Windows uses a recovery copy.
4. Retain custom forwarding secrets, `online-mode`, user firewall and backend authentication untouched. Provide a direct link to the official forwarding-security guide. Show no proxy in the game-server mod/plugin install selectors.
5. Preserve existing rc.4 features and fix the UI tab state when switching from game server to proxy.

## Known limits / publication blockers

- This environment lacks Rust/Cargo and installed Java/React runtimes; `cargo check`, `cargo test`, actual Velocity builds, live forwarding, Linux/Windows desktop behavior and final `npm run build` are **NOT VERIFIED** here. Source tests do not prove the app builds.
- Automatic backend forwarding configuration is intentionally **not** included. For modern forwarding the administrator must match forwarding secrets on both sides, protect backend ports and avoid disabling authentication before access controls are established.
- Only Velocity releases 3.x/4.x with stable official build artifacts are offered. Verify precise minimum Java versions per release notes; 4.x generally requires 25.
- Proxy's `velocity.toml` must be created by the first successful start before MOBS can edit backend routing; this is intentional to preserve upstream defaults and secrets.
- IPv6 literal backend addresses and advanced Velocity options may be configured manually using the secure file editor when stopped; the guided form accepts ordinary DNS/IPv4 `host:port` only.
- Importing an existing proxy from an arbitrary directory is not supported. No network/cluster auto-discovery is claimed.

## QA

See `docs/QA_RC5.md`. No successful OS integration results are claimed.

## Publication policy

**DO NOT push** to GitHub, create tags or releases until the user explicitly requests “yayınla”.
