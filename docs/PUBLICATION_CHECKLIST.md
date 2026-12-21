# Source and installer release checklist

- Import only an approved, reviewed file snapshot into a new Git history. Do not migrate private discussions, Git metadata, binaries or workflow artifacts.
- Inspect the first commit and verify author and committer use the approved GitHub noreply identity. Verify the source and destination before pushing.
- Resolve code, asset and dependency rights; retain required third-party notices and applicable source notices.
- Keep the update feed and installer disabled until a separately reviewed and signed channel exists. Never copy credentials or keys.
- Check Windows and Linux separately. Validate NSIS, AppImage and Debian payloads before publishing any installer.
