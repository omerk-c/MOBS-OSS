# Compatibility algorithm
1. Query authoritative version metadata for each selected mod, including game_versions, loaders, side/server support, dependencies.
2. Build candidate `(Minecraft version, loader)` combinations. Intersect all REQUIRED selected mods. Treat client-only as exclude/warn; unsupported vs unknown distinctly.
3. For each candidate choose actual downloadable file for correct game version+loader+server side. Resolve transitive required dependencies, deduplicate by project ID, detect cycles and incompatible dependencies.
4. Optional dependencies are suggestions, not automatic installs. Embedded dependencies must not be reinstalled unnecessarily.
5. Rank candidate combinations by coverage, stability and loader availability; never claim guaranteed compatibility just because metadata overlaps.
6. Present matrix with green compatible, red incompatible, amber unknown, and explicit evidence/source/time.
7. Before applying, show planned changes and allow cancellation/rollback.
8. Account for version strings like `1.20.1`, `1.21.1`, `26.2`, `26.3`, `26.3.1` as strings, never floating-point numbers.
