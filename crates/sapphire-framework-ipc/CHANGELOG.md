# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.32.0...sapphire-framework-ipc-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [0.32.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.31.0...sapphire-framework-ipc-v0.32.0) - 2026-12-25

### Other

- update Cargo.toml dependencies

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.30.1...sapphire-framework-ipc-v0.31.0) - 2026-12-09

### Other

- *(deps)* bump windows-sys from 0.61.2 to 0.101.0

## [0.30.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.30.0...sapphire-framework-ipc-v0.30.1) - 2026-12-05

### Other

- update Cargo.toml dependencies

## [0.29.2](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.29.1...sapphire-framework-ipc-v0.29.2) - 2026-11-21

### Other

- update Cargo.toml dependencies

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.28.0...sapphire-framework-ipc-v0.29.0) - 2026-11-19

### Other

- update Cargo.toml dependencies

## [0.28.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.27.1...sapphire-framework-ipc-v0.28.0) - 2026-11-06

### Other

- update Cargo.toml dependencies

## [0.27.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.27.0...sapphire-framework-ipc-v0.27.1) - 2026-11-04

### Other

- update Cargo.toml dependencies

## [0.27.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.26.1...sapphire-framework-ipc-v0.27.0) - 2026-11-04

### Changed

- *(deps)* [**breaking**] corundum 0.9, whose Windows service needs no administrator ([#408](https://github.com/sapphire-turtle/sapphire-framework/pull/408))

## [0.26.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.25.0...sapphire-framework-ipc-v0.26.0) - 2026-11-03

### Other

- update Cargo.toml dependencies

## [0.23.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.22.0...sapphire-framework-ipc-v0.23.0) - 2026-10-28

### Other

- update Cargo.toml dependencies

## [0.22.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.21.0...sapphire-framework-ipc-v0.22.0) - 2026-10-25

### Added

- *(ipc)* an in-process carrier, chosen per process

### Fixed

- *(ipc)* a cancelled accept on Windows keeps its waiting pipe instance ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))

### Other

- take the app directories and the settings screen from corundum-framework
- Merge pull request #288 from sapphire-turtle/feat/mobile-android
- *(deps)* Bump windows-sys from 0.59.0 to 0.61.2

## [0.20.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.19.0...sapphire-framework-ipc-v0.20.0) - 2026-10-14

### Other

- *(ipc)* retry the final reachability probe in probe_race

## [0.19.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.18.0...sapphire-framework-ipc-v0.19.0) - 2026-10-14

### Added

- *(server)* reconnect to sapphire-bridge on its own ([#244](https://github.com/sapphire-turtle/sapphire-framework/pull/244))

### Fixed

- *(ipc)* probe never removes a socket file; bind clears a dead server's
- *(ipc,server)* a probe during startup no longer strands a server; stop background sync work on shutdown ([#235](https://github.com/sapphire-turtle/sapphire-framework/pull/235))

## [0.17.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.16.0...sapphire-framework-ipc-v0.17.0) - 2026-10-13

### Added

- *(mcp)* shared MCP tools over stdio and HTTP /mcp

## [0.16.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-ipc-v0.15.0...sapphire-framework-ipc-v0.16.0) - 2026-10-12

### Other

- update Cargo.toml dependencies
