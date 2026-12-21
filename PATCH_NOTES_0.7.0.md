# MOBS 0.7.0 — enhanced playit.gg controls and public status view

## Added
- Expanded Playit integration for Linux with automatic preference for `systemctl --user`, then `systemctl`, then direct `playit` CLI fallback.
- New actions in the Playit screen: status check, start, stop, restart, and recent-log loading.
- Detailed public server information panel inspired by mcstatus-style layouts, including icon, MOTD, version, players, protocol, software, mods, plugins and SRV-like resolved address.

## Changed
- Playit status responses now return exact commands the user can run manually on Linux.
- Playit UI now exposes detected control mode, detected service name, CLI version and last command result.

## Safety
- Still does not bundle the playit agent, store secrets, or open router ports.
- Public status lookups require an explicitly saved playit address.
