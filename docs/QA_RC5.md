# MOBS rc.5 — manual Linux and Windows acceptance checklist

**Status: NOT COMPLETED. SOURCE CANDIDATE ONLY.** The authoring environment does not have Rust/Cargo or a real Velocity+Minecraft test network. Mark items completed only after running them on the target machine. No automatic publication.

## Compile and source tests

- [ ] `npm install && npm run build`
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` (no errors; review warnings)
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` (includes Velocity metadata/backend tests)
- [ ] `npm run tauri dev` starts and exits cleanly
- [ ] Repeat on **Windows x64** and **Linux x86_64** where supported

## Velocity creation

- [ ] Open Create -> select **Velocity**; select an available stable Velocity release, then a stable official build
- [ ] Choose Java 25+ for Velocity 4.x or compatible Java for chosen 3.x release; incompatible Java must be rejected before installation
- [ ] Check `velocity.jar` is downloaded with SHA-256 and JAR ZIP validation and is not saved over an existing folder
- [ ] Confirm no Minecraft `eula.txt` or `server.properties` was fabricated for the proxy
- [ ] Start: logs display Velocity startup; a real `velocity.toml` and `forwarding.secret` are created automatically by upstream Velocity
- [ ] Stop using Stop button and console `shutdown`; neither should be recorded as a crash; forced termination should show unexpected-exit report

## Proxy routing (use a closed, local test network)

- [ ] Create two dedicated stopped backend Paper servers on distinct local ports, and back them up before editing
- [ ] With proxy stopped, edit [servers] entries, including `lobby=127.0.0.1:25566`, then set a valid default try order
- [ ] Reject invalid names, duplicate backends, invalid port `0`, and unknown/default-order names; reject save while proxy is running
- [ ] Verify unrelated TOML options, secret file and forwarding settings are unchanged after editing
- [ ] Change TOML externally and verify an old edit is rejected by SHA-256 fingerprint mismatch
- [ ] Confirm safe behavior if disk permissions fail and no corrupted config is left; verify Windows recovery behavior separately
- [ ] Configure Velocity forwarding securely per PaperMC guidance and firewall backend ports BEFORE public exposure. No default unauthenticated public backend
- [ ] Confirm intended lobby/fallback routing on a local client, and verify offline/missing backend reporting

## Existing features / security regression

- [ ] Vanilla/Paper/Spigot/Purpur/Fabric/Forge/NeoForge/Quilt creation remains usable
- [ ] Proxy is excluded from Mods, Modpacks, Plugin install targets; game servers keep correct EULA prompts
- [ ] Mods/Plugin/Modpack browse/search/install continue working on their appropriate server type
- [ ] File manager, backup schedules, SHA-256 restore, console, Java changing and crash reports function as before
- [ ] Direct TCP server-status ping works with normal Java servers; do not assume a Velocity ping reveals backend plugin/mod inventories
- [ ] Switching server selection resets to a valid Console tab; the Proxy tab is present only on Velocity
- [ ] No secrets/forwarding key are logged, shared with a network API or shown in the UI

## Publication gate

- [ ] All platform-specific blockers fixed, third-party license reviewed, regression tests confirmed on user's device
- [ ] User explicitly authorizes publication by saying **“yayınla”**. Until then **DO NOT push, tag, or publish**.
