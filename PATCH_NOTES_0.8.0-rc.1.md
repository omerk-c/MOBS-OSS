# MOBS v0.8.0-rc.1 — Direct Java Ping & Modpack Discovery Redesign

**SOURCE CANDIDATE ONLY — NOT RELEASED OR PUSHED TO GITHUB.** Publication requires explicit user authorization.

## Status panel

- Removed network calls to the external `api.mcsrvstat.us` status service from `playit_public_status`.
- Added `minecraft_ping.rs`: Minecraft Java status handshake, framed VarInt packets, bounded JSON parsing, optional pong latency, direct TCP connection, conservative 9-second total timeout and SRV discovery through OS-configured DNS. Explicit `:port` takes priority over SRV.
- The existing Playit address association remains. Added connection error classification, checked-at timestamp, latency and sample players to the status response and bilingual UI.
- Do not display EULA, server software or mod/plugin inventory as if disclosed by the protocol. The status panel explicitly documents these limitations.
- The protocol handles modern Java 1.7+ Server List Ping, **not** Bedrock, legacy 1.6-only ping, server authentication, RCON, or arbitrary service probing.

## Modpack browsing

- Online catalog now mirrors Mods discovery: popular packs with no query, keyword search, game version, Fabric/Forge loader, category, environment, sorting, 24-result pages, selected pack detail and versions.
- Browse and inspect metadata **without selecting a server**; install controls require a stopped compatible managed server.
- Existing local `.mrpack` workflow, SHA-512 verification, strict official CDN allowlist, exact loader build validation, pre-install preview, conflict checks, and safe rollback were not removed.
- Debounced search, stale-result handling and loading/errors in the new catalog.

## Verification and release gate

- Existing source regression checks and new rc.1 contract checks pass.
- Rust unit tests include a local TCP mock server that verifies handshake + status reply + ping/pong framing, but **Cargo has not been run in this environment**.
- React/Vite dependencies and a Rust toolchain are unavailable in the authoring environment; do not claim a completed desktop build.
- Linux and Windows live tests remain required. See `docs/QA_RC1.md`.
- GitHub repository and Releases are untouched. Explicit **"yayınla"** instruction required before any publish step.

## External protocol references

- https://minecraft.wiki/w/Java_Edition_protocol/Server_List_Ping
- https://docs.modrinth.com/api/operations/searchprojects/
