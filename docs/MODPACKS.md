# Modpacks (dev.7)

**Modes:** From Modrinth or Local `.mrpack`.

MOBS downloads only a verified `.mrpack` from the official `cdn.modrinth.com` host, never an arbitrary URL. The user picks a **target managed, stopped server**. Search results are restricted to Modrinth projects of type `modpack`, and remote version metadata must match the target Minecraft version and Fabric/Forge loader. During review, the archive index must also declare the **exact loader version** the managed server uses.

The parser will only import server-side `.jar` entries in `mods/` and text configuration files from `config/` and `defaultconfigs/`. Other required files, unapproved file download hosts and unsupported loader types are rejected. Optional server mods can be selected explicitly. `overrides/` and `server-overrides/` precedence is respected for allowed files. Client-only files and client overrides are omitted.

After preview, the UI displays *required files, optional files, config overrides, skipped content, and existing destination conflicts*. Existing destinations are never overwritten. The commit rechecks the archive fingerprint, stops, destinations and file hashes, stages each download, and uses no-clobber hard links for the final write. Newly added files are removed if applying the batch fails; the original files remain intact. Restore an independent server backup first if you need to undo a **successful** install.

Progress is published on the existing `mobs:installation` event channel. A downloaded `.mrpack` is cached in the MOBS app-data directory (not under the server's tree), and a cached archive is never an implicit approval to install it.

**Restrictions:** No CurseForge ZIP, arbitrary ZIP or scripts; no automatic loader upgrade, world migration, or client launcher. Version metadata and matching hashes cannot guarantee mod compatibility. Test using a non-production server and backups.

## v0.8.0-rc.1 catalog experience

Use **Modpacks → From Modrinth** to discover popular packs without selecting a server. The catalog supports keyword search, Minecraft game-version, Fabric/Forge, category, environment and sort controls, 24 results per page, and project details. Choosing a target server recalculates compatibility; the server must be stopped to preview a compatible version. Project selection does **not** install files. Inspection still checks exact loader **build** and manifests before explicit confirmation. Local `.mrpack` import remains a separate tab.

The catalog uses official Modrinth API v2 facets and returns no non-modpack projects. Downloading any archive still uses the original SHA-512-verified CDN cache with no silent file overwrite.
