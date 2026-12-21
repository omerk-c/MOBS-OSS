# Security and reliability
- Download via HTTPS from allowlisted official endpoints; redirects checked; timeouts and retries bounded.
- Check SHA-256/SHA-512 when provided; refuse mismatch. Never silently trust user-supplied HTML URLs.
- Protect against zip-slip, absolute paths, symlinks, decompression bombs, overwritten files and duplicate entries.
- Install in staging directory, then atomic commit; snapshot before update/import; roll back on failure.
- Never shell interpolate filenames or user input. Limit Java process to selected instance working directory where feasible.
- EULA is explicit consent; do not modify `online-mode` automatically or bypass auth.
- Avoid bundling Minecraft binaries, paid mods, unauthorized redistributed files, or user secrets in Git.
- Log redaction, `.env` ignored, no telemetry by default.
- Respect API rate limits, platform terms, mod authors' licenses.
