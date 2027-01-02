# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.32.0...sapphire-bridge-headless-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [0.32.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.31.0...sapphire-bridge-headless-v0.32.0) - 2026-12-25

### Other

- update Cargo.lock dependencies

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.30.1...sapphire-bridge-headless-v0.31.0) - 2026-12-09

### Added

- device rename across the protocol, registry, bridge, GUI and CLI

## [0.30.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.30.0...sapphire-bridge-headless-v0.30.1) - 2026-12-05

### Other

- update Cargo.lock dependencies

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.29.2...sapphire-bridge-headless-v0.30.0) - 2026-12-03

### Added

- *(server)* [**breaking**] the app server embeds, and owns net.* and embed.* ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

### Other

- lift the peer layer out of the bridge into sapphire-framework-net ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [0.29.2](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.29.1...sapphire-bridge-headless-v0.29.2) - 2026-11-21

### Other

- update Cargo.lock dependencies

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.28.0...sapphire-bridge-headless-v0.29.0) - 2026-11-19

### Added

- *(install)* [**breaking**] install bridge and sync only, and check each download's signature

## [0.28.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.27.1...sapphire-bridge-headless-v0.28.0) - 2026-11-06

### Added

- *(desktop)* the macOS icon on the brand's tile

### Other

- faceted README icons for bridge and sync

## [0.27.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.27.0...sapphire-bridge-headless-v0.27.1) - 2026-11-04

### Other

- update Cargo.lock dependencies

## [0.27.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.26.1...sapphire-bridge-headless-v0.27.0) - 2026-11-04

### Changed

- *(deps)* [**breaking**] corundum 0.9, whose Windows service needs no administrator ([#408](https://github.com/sapphire-turtle/sapphire-framework/pull/408))

## [0.26.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.25.0...sapphire-bridge-headless-v0.26.0) - 2026-11-03

### Other

- the desktop packages' installers and updates with cargo-packager ([#403](https://github.com/sapphire-turtle/sapphire-framework/pull/403))

## [0.24.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-headless-v0.24.0...sapphire-bridge-headless-v0.24.1) - 2026-11-02

### Fixed

- *(bridge)* name the release files sapphire-bridge-headless-<os>-<arch>

## [0.23.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-v0.22.0...sapphire-bridge-v0.23.0) - 2026-10-28

### Other

- set the brand colour of the README icon to #4F7FD9
- *(bridge)* the filled app icon
- *(bridge)* add sapphire-bridge's icon and show it in its README

## [0.22.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-v0.21.0...sapphire-bridge-v0.22.0) - 2026-10-25

### Added

- *(embed, retrieve)* quantize the local model, embed images, ANN search
- *(update)* recognise cargo binstall, and let binstall install the bridge

### Other

- take the app directories and the settings screen from corundum-framework
- Merge origin/main into feat/settings-registry
- the bridge's config.toml and the config command ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))

## [0.20.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-v0.19.0...sapphire-bridge-v0.20.0) - 2026-10-14

### Added

- *(install)* one install script for every app, with the bridge
- [**breaking**] print the help on a bare invocation instead of starting the server
- verified self-update for app CLIs and sapphire-bridge

### Other

- Merge pull request #259 from sapphire-turtle/feat/bare-invocation-help
- *(update)* drop minisign; trust the GitHub release over HTTPS

## [0.16.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-bridge-v0.15.0...sapphire-bridge-v0.16.0) - 2026-10-12

### Other

- move apps/sapphire-bridge to bridge/ at the repo root
