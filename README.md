# MOBS

**Minecraft Open Build System** — a desktop application for running and managing Minecraft Java Edition servers on Windows and Linux.

MOBS brings server setup, runtime controls, logs, files, backups and extensions together in one local interface. It is built with Tauri 2, Rust, React and SQLite.

**Current version:** `0.8.0-rc.8` (release candidate). Windows has been tested manually; the project is still in active development. Some features, particularly Playit integration, need further work.

## Download and install

The easiest way to use MOBS is to install a packaged build. **You do not need Node.js, Rust, Cargo, rustup or a development environment.**

Check [GitHub Releases](https://github.com/omerk-c/MOBS-OSS/releases) for downloadable installers. If the page has no release assets yet, there is currently no published installer; see [Build from source](#build-from-source).

### Windows

1. Download the Windows `-setup.exe` installer from Releases (when available).
2. Run the installer and launch **MOBS**.
3. Install an appropriate **Java runtime/JDK** for the Minecraft server version you want to run.
4. In MOBS, select the Java executable manually if automatic discovery does not find it.

Windows requires **Microsoft Edge WebView2 Runtime**. The NSIS installer may install or download it depending on the build configuration; an existing installation is usually detected automatically.

### Linux

Download a Linux AppImage or `.deb` package from Releases when available. For an AppImage, make it executable and launch it:

```bash
chmod +x MOBS*.AppImage
./MOBS*.AppImage
```

For a Debian/Ubuntu `.deb` package:

```bash
sudo apt install ./MOBS*.deb
```

Linux requires the system WebKitGTK and related desktop libraries used by Tauri. Distribution support depends on the package and system libraries; see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

### Java is separate

MOBS itself does **not** require Java to open, but Minecraft Java Edition servers do. Choose a Java version supported by the server software and Minecraft version. Java is not bundled with MOBS, and automatic detection may be incomplete on some Windows setups. Server versions and loaders can have different Java requirements.

## Features

- **Server setup:** Vanilla, Paper, Spigot, Purpur, Fabric, Forge, NeoForge, Quilt and Velocity proxy workflows.
- **Process management:** start, stop and restart supported managed servers; send console commands and inspect live logs.
- **Monitoring:** server status, CPU/RAM usage, uptime and recent errors.
- **Configuration and files:** edit supported files and `server.properties`, with safeguards around sensitive paths and destructive operations.
- **Mods and plugins:** browse compatible releases, review dependencies and install supported content from Modrinth.
- **Modpacks:** browse Modrinth packs and import supported `.mrpack` files with compatibility and file checks.
- **Backups:** create and restore local backups of stopped servers, with optional scheduling while MOBS is running.
- **Utilities:** player management, Minecraft Java status queries, and optional integration with a separately installed Playit agent.
- **Interface:** English and Turkish language options.

Not every feature applies to every server type. Some installations require external tools or downloads (for example, Spigot BuildTools). MOBS does not redistribute Minecraft server binaries or Java.

## First server

1. Open MOBS and start the **new server** workflow.
2. Choose the server software and an available Minecraft version or build.
3. Choose a new server folder, Java executable and memory allocation.
4. Review the requested downloads and accept Minecraft's EULA only if you agree to it.
5. Start the server, follow progress in **Console**, and confirm the server works locally before exposing it to the internet.

Back up worlds before making major changes. Use official account authentication (`online-mode=true`) and consider enabling the whitelist for internet-accessible servers.

## Build from source

These instructions are for contributors and users who prefer to build their own copy. A source build needs additional tooling that **installed MOBS users do not need**.

### Prerequisites

- Node.js **22 LTS** with npm
- Rust and Cargo via [rustup](https://rustup.rs/), using the stable toolchain
- Git
- Native [Tauri v2 dependencies](https://v2.tauri.app/start/prerequisites/) for your operating system
- **Windows:** Visual Studio 2022 C++ Build Tools, Windows SDK, and the Rust MSVC toolchain (`x86_64-pc-windows-msvc`)
- **Linux:** WebKitGTK 4.1 development libraries, appindicator, librsvg and `patchelf` (package names vary by distribution)

### Clone and run

```bash
git clone https://github.com/omerk-c/MOBS-OSS.git
cd MOBS-OSS
npm install
npm run tauri dev
```

### Validate the project

```bash
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
python -m unittest discover -s tests -v
```

### Build desktop packages

**Windows (PowerShell):**

```powershell
npm.cmd install
npm.cmd run tauri build -- --bundles nsis
```

The installer is generated in `src-tauri/target/release/bundle/nsis/`.

**Linux:**

```bash
npm install
npm run tauri build -- --bundles appimage,deb
```

Output packages are located under `src-tauri/target/release/bundle/`. Linux bundles should be built on Linux, and Windows NSIS installers on Windows. Cross-compilation is not part of the supported workflow.

> On Windows PowerShell, `npm.cmd` avoids the common execution-policy restriction on `npm.ps1`. Building from source is not the same as installing a prebuilt MOBS release.

## Project structure

```text
src/                   React + TypeScript interface
src-tauri/src/         Rust backend and server management
src-tauri/tauri.conf.json
src-tauri/tauri.*.conf.json
src-tauri/icons/       Desktop app icons
tests/                 Source and regression tests
docs/                  Technical documentation
.github/workflows/     Continuous integration
```

Local servers, worlds, databases, credentials and downloaded runtimes should not be committed. See `.gitignore` and [Security](docs/SECURITY.md).

## Known limitations

- **Playit:** integration needs additional testing and fixes. Use the official Playit application/dashboard if MOBS controls fail. Playit is a separate product and is **not bundled**.
- **Java on Windows:** automatic discovery may miss installed Java versions; manually select `java.exe` when necessary.
- **Windows server process window:** starting Java can open an additional console window on some systems.
- **Updates:** application update discovery and installation are disabled in this snapshot. Check Releases manually.
- Some advanced server integrations and installers have not been exhaustively tested across all supported platforms.

Please include your OS, MOBS version, server software/version and relevant **redacted** error messages when [reporting a problem](https://github.com/omerk-c/MOBS-OSS/issues).

## Privacy and security

MOBS runs locally and stores its application data on your machine. Some features contact official Minecraft, Modrinth, PaperMC or GitHub endpoints to retrieve software metadata and downloads. Playit uses its own separate service and account.

Only install mods, plugins and server files from sources you trust. Do not publish Minecraft worlds, credentials, server tokens, logs containing player information, or private configuration files in issues. Review all downloads and network exposure settings before opening a public server.

## Contributing

Bug reports, documentation improvements and focused pull requests are welcome. See [Contributing](.github/CONTRIBUTING.md). For larger changes, open an issue first to discuss the proposed behavior and compatibility considerations.

## License and attribution

Copyright © 2026 [omerk-c](https://github.com/omerk-c).

The MOBS project source in this repository is licensed under the **GNU General Public License, version 3 only**; see [LICENSE](LICENSE), [NOTICE](NOTICE), and [Third-party notices](THIRD_PARTY_NOTICES.md). Third-party dependencies keep their own licenses.

MOBS is an independent project. It is **not affiliated with, endorsed by or approved by Mojang or Microsoft**. Minecraft, related trademarks and third-party server software remain the property of their respective owners. Modrinth and Playit are separate services.
