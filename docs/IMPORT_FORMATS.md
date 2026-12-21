# Modpack import specification
## `.mrpack`
Use official Modrinth specification; ZIP container with `modrinth.index.json`, dependencies, files, hashes and environment tags. Respect `overrides/` then `server-overrides/`; do not copy client-only overrides into server. Download from permitted URLs and verify hashes. Reject traversal/symlinks/zip bombs.

## `.zip`
Accept recognized serverpack layouts or explicit user-provided `mods/`, `config/`, manifest. Preview and require user approval. Not every arbitrary zip is a modpack. Avoid running bundled scripts or binaries automatically.

## `.html`
Parse as UNTRUSTED document. Extract visible mod titles, relevant project links (Modrinth/CurseForge), and maybe versions. No script execution, no remote resources. Search candidates, ask user to confirm matches; do not infer exact mod ID from a loose title. Output import report of found/missing/ambiguous entries.

## CurseForge
Implement only when API access, redistribution rules, authentication and supported manifest workflow are verified. Never scrape or bypass access controls. Minecraft7.net or other mirrors are not default trusted sources.
