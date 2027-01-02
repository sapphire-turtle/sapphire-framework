# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-core-v0.32.0...sapphire-sync-core-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-core-v0.29.2...sapphire-sync-core-v0.30.0) - 2026-12-03

### Added

- [**breaking**] nothing the apps use reaches the bridge any more ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server is the sync node ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-core-v0.28.0...sapphire-sync-core-v0.29.0) - 2026-11-19

### Other

- [**breaking**] timestamps are jiff's, not chrono's

## [0.14.1](https://github.com/sapphire-turtle/sapphire-sync/compare/sapphire-sync-core-v0.14.0...sapphire-sync-core-v0.14.1) - 2026-10-25

### Other

- update Cargo.toml dependencies

## [0.14.0](https://github.com/sapphire-turtle/sapphire-sync/compare/sapphire-sync-core-v0.13.0...sapphire-sync-core-v0.14.0) - 2026-10-15

### Other

- *(license)* per-component license files; desktop under GPL-3.0-or-later

## [0.13.0](https://github.com/sapphire-turtle/sapphire-sync/releases/tag/sapphire-sync-core-v0.13.0) - 2026-10-13

### Added

- framework command surface (serve, status, service) + mounted SyncRuntime
- app context and facade re-export

### Other

- *(release)* set up release-plz for the first release at 0.13.0
- *(deps)* drop the unused tracing dependency from the CLI and core
- describe the embedding-stack guard, not a retrieve-free graph
- workspace scaffold (root workspace, core lib, server-embedded CLI skeleton)
