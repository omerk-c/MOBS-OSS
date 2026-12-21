# Security policy

MOBS is currently a release candidate. No supported stable version or guaranteed response time is claimed.

## Reporting vulnerabilities

Do not post credentials, exploit details, private player data, or sensitive server files in public issues. Use GitHub's private vulnerability reporting if enabled, or contact the maintainer privately through their published contact channel. If no private channel is available, ask in an issue for a private contact without including vulnerability details.

Include the MOBS version, affected platform, scope, minimal reproduction with synthetic data, and potential impact. Allow the maintainer to investigate before disclosing details publicly.

## Security boundaries

See [security and reliability](docs/SECURITY.md) for design requirements. Keep Minecraft authentication enabled, verify downloaded artifacts, use backups before destructive operations, and do not expose administrative interfaces unnecessarily. Automatic updates must remain disabled without trusted verification configuration.

Do not conduct tests on systems or repositories without authorization.
