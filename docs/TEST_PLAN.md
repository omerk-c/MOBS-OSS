# Acceptance test plan
## Automated
- Version metadata parser: release, snapshot, 26.x versions, malformed payload, offline/cache.
- Loader availability and Java detection: missing, incompatible, valid.
- Dependency resolver: simple, transitive, cycle, conflict, optional, client-only, no matching versions.
- Archive importer: valid mrpack, bad hash, traversal, zip bomb, missing manifest, overrides ordering.
- HTML importer: no scripts, candidate matching, ambiguity, unsupported URLs.
- server.properties: boolean/int/string, preservation, invalid input.
- Instance lifecycle: stop gracefully, crash detection, logs, rollback.

## Real smoke tests (network required)
- Create a temporary Fabric server for an actually supported version, install and launch to ready state, stop cleanly.
- Create a temporary Forge server for an actually supported version, install and launch to ready state, stop cleanly.
- Search a real server-side mod, verify file hash, install it with required dependencies, start server and inspect logs.
- Import a known `.mrpack` with server-overrides and launch if supported.
- Confirm EULA cannot be auto-accepted, no unauthorized downloads.

## Reporting
Use PASS / FAIL / BLOCKED / NOT RUN per case. Attach commands, versions, dates, relevant logs. Do not claim tests passed without executing them.

## v0.4.0 test checklist (must run on real desktop hosts)

- [ ] Import an existing stopped Fabric server from a folder with `fabric-server-launch.jar`; verify no source file modification.
- [ ] Import an installed modern Forge server using platform-correct `win_args.txt` / `unix_args.txt`; verify Java can launch with user-supplied game/loader versions.
- [ ] Refuse duplicate, nested, symlinked and unrecognized server directories.
- [ ] Unregister-only leaves all files; archive and restore preserves original files and metadata.
- [ ] Permanent deletion refuses wrong name, wrong full path, absent checkbox, active process, root/home/app folders and overlapping managed server locations.
- [ ] Permanent deletion removes only the explicitly registered throwaway server folder; backups remain in app data.
- [ ] Manually back up a stopped test server; inspect `.zip` contents and SHA-256; restore to a new folder while preserving the old folder.
- [ ] Refuse backup of a running server and of a directory containing symlinks.
- [ ] Reject altered hashes, unsafe paths, duplicate entries and ZIP archive path traversal.
- [ ] Set 1-hour auto backup and retention 1–30, confirm persistence across restart and no backups while MOBS is closed.
- [ ] Verify large world files, disk-full and read-only folders, controlled failures and retention behavior.
- [ ] Build and run on Windows 10/11 and Ubuntu/Arch or CachyOS.
