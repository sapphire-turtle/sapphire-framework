# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.32.0...sapphire-sync-headless-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.30.1...sapphire-sync-headless-v0.31.0) - 2026-12-09

### Other

- update Cargo.lock dependencies

## [0.30.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.30.0...sapphire-sync-headless-v0.30.1) - 2026-12-05

### Other

- update Cargo.lock dependencies

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.29.2...sapphire-sync-headless-v0.30.0) - 2026-12-03

### Added

- [**breaking**] nothing the apps use reaches the bridge any more ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server is the sync node ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [0.29.2](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.29.1...sapphire-sync-headless-v0.29.2) - 2026-11-21

### Other

- update Cargo.lock dependencies

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.28.0...sapphire-sync-headless-v0.29.0) - 2026-11-19

### Added

- *(install)* [**breaking**] install bridge and sync only, and check each download's signature

## [0.28.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.27.1...sapphire-sync-headless-v0.28.0) - 2026-11-06

### Other

- update Cargo.lock dependencies

## [0.27.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.27.0...sapphire-sync-headless-v0.27.1) - 2026-11-04

### Other

- update Cargo.lock dependencies

## [0.27.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.26.1...sapphire-sync-headless-v0.27.0) - 2026-11-04

### Changed

- *(deps)* [**breaking**] corundum 0.9, whose Windows service needs no administrator ([#408](https://github.com/sapphire-turtle/sapphire-framework/pull/408))

## [0.26.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-headless-v0.25.0...sapphire-sync-headless-v0.26.0) - 2026-11-03

### Other

- update Cargo.lock dependencies

### Moved

- sapphire-sync now lives in sapphire-framework's repository, under `sync/` (sapphire-framework#394), and is released with the framework, at its version and under its `v{version}` tag: the next release jumps from 0.15 to the framework's. Releases and the update check come from https://github.com/sapphire-turtle/sapphire-framework/releases. The desktop app's license is now the framework's, `MIT OR Apache-2.0`.

### Changed

- [**breaking**] sapphire-framework 0.24.0. `workgroup`, `device` and `embedding` are gone from `sapphire-sync`: run them as `sapphire-bridge workgroup|device|embedding`. `external-device` is now `api-key` (the old name is a hidden alias for this release); keys are per workspace, kept in `<workspace>/.sapphire-sync/api_keys/`, and `api-key add` requires `--profile read-only|read-write|admin`. Keys that existed before become read-only: a client that writes over HTTP gets 403 until it has a new key. The `sapphire-bridge` crate is now `sapphire-bridge-headless` (the command keeps its name). On Windows, settings and data move from `%APPDATA%` to `%LOCALAPPDATA%\sapphire-sync` on the first start; on macOS the LaunchAgent is relabelled `org.sapphire-turtle.sapphire-sync` by `service install`. Upgrade `sapphire-bridge` together with this release.

## [0.14.1](https://github.com/sapphire-turtle/sapphire-sync/compare/v0.14.0...v0.14.1) - 2026-10-25

### Added

- let cargo binstall install the release binaries

### Other

- update to sapphire-framework 0.22
- *(desktop)* start through sapphire-framework's gui::app::run

### Changed

- [**breaking**] sapphire-framework 0.22.0. `serve` restarts in place on `server.restart`, the server's settings move from `server.toml` to `config.toml` (migrated on the first start), `config list|get|set|unset` reads and writes the settings, and `workgroup`, `device`, `embedding`, `external-device` and `workspace show` go through the running server. Upgrade `sapphire-bridge` together with this release: an older bridge fails the handshake.

## [0.14.0](https://github.com/sapphire-turtle/sapphire-sync/compare/v0.13.0...v0.14.0) - 2026-10-15

### Added

- *(cli)* [**breaking**] sapphire-framework 0.20.0; print the help on a bare invocation
- *(cli)* serve before the bridge is up, and reconnect after it restarts

### Fixed

- *(cli)* [**breaking**] drop the deprecated global --workspace-dir

### Other

- Merge pull request #16 from sapphire-turtle/chore/framework-0.19
- *(license)* per-component license files; desktop under GPL-3.0-or-later

## [0.13.0](https://github.com/sapphire-turtle/sapphire-sync/compare/v0.12.1...v0.13.0) - 2026-10-13

### Added

- *(api)* split out the server's own API as sapphire-sync-api
- sync disable + app status rows
- framework command surface (serve, status, service) + mounted SyncRuntime

### Fixed

- *(cli)* drop the `--workspace-dir` guard from `sync disable`
- *(cli)* run `sync disable` on the server's workspace, not the cwd's
- *(cli)* drop the `not synced` status row
- *(cli)* mount sync on an explicit `serve`
- *(cli)* send the API version in the IPC handshake
- error format, bridge-less one-shot dispatch, env-guard capture, test assertions

### Other

- *(release)* set up release-plz for the first release at 0.13.0
- *(deps)* move to sapphire-framework 0.18.0
- *(deps)* move to sapphire-framework 0.16.0
- *(deps)* move to sapphire-framework 0.15.0 from crates.io
- *(deps)* drop the unused tracing dependency from the CLI and core
- address task 5 review minors (helper locality, test naming, honest comments)
- conflict, missing-root and filtering e2e scenarios
- remove probe-era diagnostics and unused deps from the e2e harness
- two-host e2e harness and propagate scenario (Task 4)
- workspace scaffold (root workspace, core lib, server-embedded CLI skeleton)
