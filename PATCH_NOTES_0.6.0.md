# MOBS 0.6.0 — playit.gg agent controls (development source)

Based on the user's verified working v0.5.0 source. Earlier MOBS features have been retained.

## Added

- Dedicated **Playit tunnels** page with EN/TR translations.
- Server selector with actual local Minecraft port, online-mode and whitelist status read from `server.properties`.
- Save an optional **manually verified** public playit address locally in SQLite. Only a strict hostname and optional port are accepted.
- Configure the executable path for the **separately installed** official playit CLI in local MOBS Settings; default `playit` on PATH.
- Explicit **Check CLI**, **Start agent service**, and **Stop agent service** controls using fixed process arguments, no shell, a twelve-second timeout and suppressed command output.
- Service-wide confirmation checkbox before starting/stopping; refuse start for a server without `online-mode=true` or a valid server-port.
- Links to the playit download page, account dashboard and current terms. Separate official agent, no redistribution and no account token storage.
- New Rust unit tests for strict public-address validation, config reading, and executable selection. Project-level static regression tests added.

## Non-features and limitations

- **No one-click tunnel creation**: the official playit dashboard must be used to create/configure tunnels. No undocumented API calls.
- Checking CLI status or running start/stop is **not proof of a working tunnel**. Public address is a local note and unverified.
- A single installed playit agent may manage several unrelated tunnels; start/stop affects all of them.
- No bundled agent binary, administrator elevation, custom command execution, account login or credentials.
- Real Windows/Linux Rust builds and network integration tests remain to be run on a developer machine.

See docs/PLAYIT.md for setup and current third-party terms.
