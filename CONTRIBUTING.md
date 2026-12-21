# Contributing to MOBS

MOBS is a desktop application for managing Minecraft Java Edition servers. See the [README](README.md) for prerequisites and build instructions.

## Proposals and bug reports

- Describe expected and actual behavior, OS, MOBS version, server type and version, Java version, and reproducible steps.
- Use synthetic examples and redact credentials, player information, IP addresses, local account names, paths, and logs.
- Report security-sensitive issues privately (see [Security](SECURITY.md)).
- Keep pull requests focused, explain changes and risks, and include regression coverage where possible.

## Validation

Install dependencies with `npm ci`, then run:
```sh
python -m unittest discover -s tests -v
node --test tests/st02_server_selection.test.cjs tests/st02_plugin_ownership.test.cjs
npm run typecheck
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml
```
Build and smoke-test native Tauri packages on the relevant platform before proposing a release. Never commit generated build assets, local server data, or secret keys.

## Licensing

The MOBS project source in this repository is licensed under GPL-3.0-only; see [LICENSE](LICENSE) and [NOTICE](NOTICE). Submit only contributions you are authorized to license under these terms. Preserve all applicable third-party notices.
