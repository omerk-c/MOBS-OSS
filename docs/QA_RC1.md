# rc.1 acceptance / verification matrix — 2026-11-11

**Status after compile hotfix 1:** Three compiler errors reported from dev.8/rc.1 were corrected in source (`E0061`, `E0308`, non-ASCII raw byte literal). Full Rust compilation and desktop integration remain **NOT RUN/BLOCKED** in the authoring environment. This candidate is **not published**. PASS describes only tests actually run; NOT RUN/BLOCKED are not treated as successful.

| Check | Result | Notes |
| --- | --- | --- |
| Python source/UI/SQLite regression contracts | PASS | Run `python -m unittest discover -s tests -q`; includes earlier dev milestones and rc.1 source checks. |
| TypeScript/TSX parser syntax + key parity | PASS | Parsed with globally available TypeScript compiler; EN/TR parity checked; not a full typecheck. |
| Rust direct-ping local TCP mock unit test | NOT RUN | Test source included in `minecraft_ping.rs` (`cargo test` required). |
| Rust compile / unit tests | BLOCKED | No `cargo` / `rustc` installed in authoring environment. |
| `npm install`, `npm run build` | BLOCKED | Required npm packages absent. |
| Live direct Minecraft Java ping, player count, offline timeout and SRV | NOT RUN | Requires reachable Minecraft Java server/tunnel and real desktop runtime. |
| Live Modrinth search/filter/sort/pagination and remote `.mrpack` import | NOT RUN | Requires runtime and server fixture; use a throwaway stopped server. |
| Linux x86_64 full desktop integration | NOT RUN | Run on a Linux host with Tauri/GTK prerequisites. |
| Windows x64 desktop smoke and installer | NOT RUN | Run on supported Windows 10/11 test host. |
| GitHub push/tag/release | **NOT REQUESTED** | **DO NOT PUBLISH** without explicit user instruction. |

## Developer commands (project root)

```sh
npm install
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

## Manual test scenarios

1. Start a throwaway Fabric server and query `localhost:25565`: verify true MOTD/version/players, status and measured ping. Stop the server and recheck: offline with a meaningful refusal/timeout.
2. Query a hostname with an `_minecraft._tcp` SRV record and no port. Confirm target/port shown. Query the same hostname with an explicit port and confirm SRV bypass.
3. Query an invalid hostname, non-Java port, unreachable port and slow endpoint. Confirm bounded timeout, no UI freeze, no fabricated mod list.
4. Browse Modrinth modpacks with no server selected. Change filters, sort, paginate, inspect a pack, then select a server and recheck compatibility.
5. On a **throwaway stopped server** review a compatible `.mrpack`; verify preview, SHA-512 checking, disallowed file paths, no overwrite, and rollback when installation fails.
6. Test older dev.6 backups/restore, Java compatibility warning, clean Stop and unexpected exit report, Playit manual/automatic policies, file manager Ctrl+F, and player list.
7. Repeat core app launch, install, stop, status lookup and safe modpack preview on Windows; do not assert Playit automatic lifecycle works on Windows (Linux systemd only).

Once all required checks pass, provide build logs and a release-readiness review. **Wait for the user's explicit “yayınla” before any GitHub changes.**
