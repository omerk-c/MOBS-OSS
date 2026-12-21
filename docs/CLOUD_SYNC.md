# Cloud sync-folder bridge (v0.5.0)

This version uses **a local folder that is synchronized by another desktop app**, rather than logging into cloud accounts using their APIs.

## Set up

1. Set up Google Drive for desktop or Dropbox's desktop sync client using its own official software. MOBS does not configure, redistribute or authenticate those clients.
2. In that sync client, create a subfolder dedicated to MOBS backups (for example, `MOBS-backups`). Ensure its contents are actually available offline on your computer; online-only virtual paths may not support writing/hard links.
3. Open MOBS → Backups, choose a server, browse for this dedicated folder, enable **Automatically copy every new local backup**, then **Save sync settings**.
4. Use **Back up now** while the server is stopped. MOBS creates and verifies a local ZIP and then copies it into your chosen folder. Manual **Copy to sync folder** is also available for existing locally recorded backups.
5. Independently inspect the Drive/Dropbox client to confirm the ZIP is uploaded. Local copy success does **not** imply cloud upload success.

## Recovery

Download the exported ZIP and keep it as a regular file on disk. In MOBS → Backups, choose **Restore a downloaded ZIP**, inspect it, verify that the server name/version are what you expect, and approve restoration. A new directory is created under the default server directory, with a new MOBS record. The existing server is not replaced. MOBS does not delete the downloaded ZIP.

## Safety and privacy

- Backups are plain, unencrypted ZIP archives. Server files may contain private data. Do not expose the cloud folder publicly, and consider using an independently encrypted storage solution.
- No API token, password or OAuth credential is requested or saved by MOBS.
- Copying needs a writable local destination that supports hard links, and spare space for a temporary copy. Virtual mount / filesystem support varies.
- Old exports are not automatically removed from the sync folder; manually manage cloud storage quotas.
- Exports and automatic backups work only while MOBS is running. Running servers are deliberately skipped to avoid inconsistent game saves.
- For recovery from an untrusted ZIP, verify its source. MOBS validates archive paths, entry count, manifest, checksum during preview/restore, and extracts into a fresh staging folder, but does not cryptographically authenticate who created a backup.

## Future work

A separate opt-in OAuth/PKCE integration can offer direct Drive/Dropbox uploads with progress, verified remote metadata, cancellation and remote retention. This is **not** part of v0.5.0. playit.gg is a separate later networking feature, subject to the service's official terms.
