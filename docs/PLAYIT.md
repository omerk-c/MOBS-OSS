# playit.gg desktop integration — MOBS v0.6.0

**Scope:** User-controlled integration with a **separately installed**, official playit.gg desktop agent. This is not a bundled client, a router port-forwarder, or a direct API integration.

## Setup

1. Install playit from https://playit.gg/download or the project's official GitHub releases. Follow the vendor's account and agent setup. MOBS does not download, redistribute, modify or automatically install playit binaries.
2. Create/import a Minecraft Java server in MOBS, agree to Minecraft's EULA, and check that the local server works first.
3. In `server.properties`, use `online-mode=true`; consider `white-list=true` to limit joining players. Set a valid `server-port`, e.g. the current port shown in MOBS; restart the server after editing properties.
4. In the **official playit dashboard** (https://playit.gg/account), create/verify a Minecraft Java tunnel targeting the host and local port where your Minecraft server listens. Do not guess the assigned public hostname.
5. In **MOBS → Playit tunnels**, select the managed Minecraft server. Inspect the local port and authentication status. Paste the **actual public address** from your playit dashboard if you want it recorded for reference. MOBS does not verify this address; it will not open it as a URL or send data to it.
6. Optionally use **Check CLI**, then explicitly acknowledge that the playit service is **global**. Start/stop actions invoke the official CLI's `start` and `stop` subcommands. They may affect tunnels belonging to other programs and may require service permissions. If CLI controls are unavailable, operate the agent from its official window and dashboard.

### Path handling

The default executable is `playit` from your local PATH. For a downloaded official binary you can select its **absolute path** in MOBS; the filename must begin with `playit`. Only binaries from sources you trust should ever be selected. The path is stored with MOBS's existing local settings. **No playit secret key, password, agent configuration file or API token is stored in MOBS.**

### Limitations (intentional)

- The CLI `status` command succeeding confirms only that the request was accepted, **not** tunnel connectivity. MOBS cannot inspect or verify remote reachability, service health, or public address in this version.
- Tunnel creation and account registration happen in the official playit UI; MOBS does **not** call undocumented service APIs.
- `start` / `stop` are **global agent service controls**, not per-server tunnel controls. MOBS does **not** try to spawn a hidden service or alter firewall/router settings.
- The official portable builds may not expose working service controls. Use the vendor's app if needed.
- A third-party tool alone does not make a local Minecraft server functional. Check local server status, official authentication and firewall configuration if connections fail. Do not publish private worlds or server data.
- No third-party playit code, logo or binary is included in the MOBS archive.

## Attribution and terms

playit.gg is a service of Developed Methods LLC. **MOBS is not affiliated with or endorsed by playit.gg.** Use the service under its current terms: https://playit.gg/terms/. Its agents are published under BSD-2-Clause; service distribution and reselling are separately restricted by the website's terms, so this app does not redistribute their binaries or sell access to their tunnels.

Official references checked 2026-11-09:

- https://github.com/playit-cloud/playit-agent/blob/master/README.md
- https://github.com/playit-cloud/playit-agent/blob/master/packages/playit-cli/src/main.rs
- https://playit.gg/terms/

## v0.8.0-dev.5: opt-in automation

- **MOBS → Playit tunnels → Lifecycle automation** offers per-server auto-start and separate optional auto-stop. Both options are disabled on upgrade by default.
- Auto controls are intentionally **Linux systemd-only** in this development version, whether the `playit.service` unit is installed for the current user or system-wide. Windows and portable CLI continue to have manual controls only, not an unattended controller.
- This does **not** create a playit account/tunnel, detect whether a public tunnel works, or verify the Minecraft connection remotely. Configure and verify the tunnel in the official Playit dashboard.
- Auto-start runs **after Java was launched**, asynchronously. It requires `online-mode=true`, a valid server port, explicit acknowledgement of the global service effects and a supported installed Playit service. If auto-start fails, the local Minecraft server continues running and the error is written to its MOBS console.
- If auto-stop is opted into, MOBS only issues a stop **after it observes the Minecraft process has exited**, if MOBS itself started the Playit service in the **current app session**, and no other MOBS-managed Minecraft server is running. An existing Playit service is never claimed by MOBS merely because it is already active. The systemd `MainPID` is recorded for an owned service and checked before auto-stop; external restarts or unavailable PID cancel automatic stopping. Manual Playit controls relinquish ownership.
- **Global service warning:** even if MOBS owns a start operation, the Playit agent may have other configured tunnels. Enabling auto-stop means you accept that those tunnels may also be interrupted. We recommend leaving auto-stop disabled if you share the agent.
- Auto-stop is best-effort: it requires MOBS to remain open and poll `server_status` to notice the process exit; closing MOBS won't automatically shut down Playit. Service ownership is not persisted between app sessions.
- `playit` executable paths may now resolve trusted distro-style symlinks such as `/usr/bin/playit` pointing to `/opt/playit/playit`. Do not choose arbitrary executables; install from the official Playit source.

## v0.8.0-rc.1 direct Java status lookup

The "Get server information" control now uses Minecraft Java **Server List Ping** over TCP directly to the given address, rather than a third-party status API. A hostname without a port first checks the DNS `_minecraft._tcp.<hostname>` SRV record using system DNS; an explicit port bypasses SRV. TCP connection and overall response are time-limited, packet lengths are bounded, and malformed JSON/packet framing is refused. Errors are displayed as DNS, timeout, refused, protocol or other network failures rather than guessed server state. If a player icon or sample is not supplied, it is left blank. The protocol does **not** disclose an authoritative list of mods/plugins, full server software, or EULA acceptance; these are intentionally not claimed.

A reachable Java Edition status endpoint is required. This is not a tunnel health guarantee: the installed Playit service, public network path, and Minecraft listener can fail independently.
