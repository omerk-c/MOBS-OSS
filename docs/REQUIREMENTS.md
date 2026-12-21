# MVP functional requirements
R1. Search Minecraft Java versions dynamically; release/snapshot flag and source/time shown.
R2. Install Forge/Fabric from verified upstream installers; inspect real outputs and run successfully.
R3. Detect appropriate Java executable; present actionable mismatch error.
R4. User must explicitly accept Minecraft EULA before launch; default online-mode=true; do not bypass authentication.
R5. Search Modrinth by name and filter by loader, game version, server compatibility; paginate and sort.
R6. Before Minecraft version selection, basket of mods shows compatible version/loader intersection, unavailable/unknown cases.
R7. Required dependency install plans show provenance and user confirmation; never silently install optional mods.
R8. Install/remove/update mods with backups and no duplicate/conflicting version states.
R9. Import .mrpack, supported zip packs, HTML mod names/links with preview; avoid blindly executing/importing HTML.
R10. Start/stop/restart instance; live logs; memory options; editable server.properties.
R11. User-facing UI in Turkish, clear actionable error messages, keyboard-friendly layout.
R12. Windows 10/11 x64 and Linux x86_64 from one codebase; no false claims about any platform until tested.
R13. Preserve original project attribution and applicable third-party license notices.

Non-goals: Docker, remote management, RCON, plugin management, AI analysis.
