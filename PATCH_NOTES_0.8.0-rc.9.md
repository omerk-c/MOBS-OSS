# MOBS OSS 0.8.0-rc.9

Release candidate, not a stable release. This is the first proposed installer release from the independent MOBS OSS repository.

- Includes the RC9 stabilization work present in the initial public source and the Windows/Linux build fixes merged in PR #1.
- Intended packages: Windows x64 NSIS, Linux x86_64 AppImage and Debian package.
- Online application updates remain disabled. The Windows build is unsigned unless the release explicitly says otherwise.
- A separate repository does not isolate app data. Use a disposable OS profile or a VM for a preview and back up existing server data before trying it.
- A successful CI package build is not evidence of clean install, launch, upgrade, or uninstall on a real desktop.
