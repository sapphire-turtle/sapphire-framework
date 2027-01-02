# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.32.0...v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace
- *(workspace)* sync_retrieve also sweeps vanished paths
- *(workspace)* sync_full and sync_retrieve say what each re-indexes

## [0.32.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.31.0...v0.32.0) - 2026-12-25

### Fixed

- *(workspace)* review round 1 — doc wording and cli-kind coverage ([#479](https://github.com/sapphire-turtle/sapphire-framework/pull/479))
- *(workspace)* the keys migration covers every kind, not just the caller's ([#276](https://github.com/sapphire-turtle/sapphire-framework/pull/276))

### Other

- Merge pull request #479 from sapphire-turtle/maintain/sapphire-framework-276-keys-migration-all-kinds
- *(deps)* bump the cargo group across 1 directory with 13 updates

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.30.1...v0.31.0) - 2026-12-09

### Added

- device rename across the protocol, registry, bridge, GUI and CLI

## [0.30.1](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.30.0...v0.30.1) - 2026-12-05

### Other

- update Cargo.toml dependencies

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.29.2...v0.30.0) - 2026-12-03

### Added

- *(server)* [**breaking**] the app server embeds, and owns net.* and embed.* ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- the protocol prefix and the device ledger's home in the workspace ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [0.29.2](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.29.1...v0.29.2) - 2026-11-21

### Other

- update Cargo.toml dependencies

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.28.0...v0.29.0) - 2026-11-19

### Other

- [**breaking**] timestamps are jiff's, not chrono's

## [0.28.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.27.1...v0.28.0) - 2026-11-06

### Other

- update Cargo.toml dependencies

## [0.27.1](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.27.0...v0.27.1) - 2026-11-04

### Fixed

- *(deps)* corundum 0.9.1, so a Windows update installs and restarts the app ([#410](https://github.com/sapphire-turtle/sapphire-framework/pull/410))

## [0.27.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.26.1...v0.27.0) - 2026-11-04

### Changed

- *(deps)* [**breaking**] corundum 0.9, whose Windows service needs no administrator ([#408](https://github.com/sapphire-turtle/sapphire-framework/pull/408))

## [0.26.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.25.0...v0.26.0) - 2026-11-03

### Added

- [**breaking**] corundum 0.8, the desktop packages on cargo-packager ([#403](https://github.com/sapphire-turtle/sapphire-framework/pull/403))
- *(workspace)* [**breaking**] default the workspace to <data dir>/workspaces/default, not the cwd

## [0.23.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.22.0...v0.23.0) - 2026-10-28

### Other

- update Cargo.toml dependencies

## [0.22.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.21.0...v0.22.0) - 2026-10-25

### Added

- *(embed, retrieve)* quantize the local model, embed images, ANN search
- *(workspace)* read and write binary files; skip non-UTF-8 content when indexing

### Other

- take the app directories and the settings screen from corundum-framework

## [0.21.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.20.0...v0.21.0) - 2026-10-16

### Added

- *(gui)* start a desktop app's window with `app::run` (eframe feature)

## [0.20.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.19.0...v0.20.0) - 2026-10-14

### Other

- deprecate client-side workspace selection and the old registry

## [0.17.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.16.0...v0.17.0) - 2026-10-13

### Added

- *(mcp)* shared MCP tools over stdio and HTTP /mcp

### Fixed

- *(logging)* print the console log to stderr, not stdout ([#232](https://github.com/sapphire-turtle/sapphire-framework/pull/232))

## [0.16.0](https://github.com/sapphire-turtle/sapphire-framework/compare/v0.15.0...v0.16.0) - 2026-10-12

### Other

- deprecate current-directory marker discovery

## [0.14.0](https://github.com/fluo10/sapphire-framework/compare/v0.13.0...v0.14.0) - 2026-09-08

### Fixed

- *(track)* store mtimes in nanoseconds and compare file size too ([#118](https://github.com/fluo10/sapphire-framework/pull/118))
