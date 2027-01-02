# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.32.0...sapphire-framework-server-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace
- Merge pull request #490 from sapphire-turtle/maintain/sapphire-framework-488-admit-race
- *(sync)* name the #488 test for what it asserts, and pin the pre-state
- merge main into the #488 race fix
- *(sync)* settle the first dial before a test rewrites the device ledger

## [0.32.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.31.0...sapphire-framework-server-v0.32.0) - 2026-12-25

### Added

- *(cli)* show the primary and secondary device
- *(sync)* a device of higher priority takes the primary role back

### Other

- *(sync)* give a root added after the start its own temp dir
- Merge pull request #463 from sapphire-turtle/release-plz/2026-12-06T04-26-57Z

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.30.1...sapphire-framework-server-v0.31.0) - 2026-12-09

### Added

- device rename across the protocol, registry, bridge, GUI and CLI

### Other

- rustfmt the device-rename edits

## [0.30.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.30.0...sapphire-framework-server-v0.30.1) - 2026-12-05

### Fixed

- *(sync)* keep the server answering while a replica commit waits on the disk

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.29.2...sapphire-framework-server-v0.30.0) - 2026-12-03

### Added

- [**breaking**] nothing the apps use reaches the bridge any more ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(gui)* [**breaking**] the window talks to its app server alone ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server embeds, and owns net.* and embed.* ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* device import-workgroup, the one-time move off the bridge ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server is the sync node ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

### Other

- Merge branch 'refactor/gui-one-mode' into refactor/apps-off-bridge
- Merge remote-tracking branch 'origin/main' into refactor/gui-one-mode
- *(deps)* take the open dependabot bumps together
- lift the peer layer out of the bridge into sapphire-framework-net ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [0.29.2](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.29.1...sapphire-framework-server-v0.29.2) - 2026-11-21

### Other

- update Cargo.toml dependencies

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.28.0...sapphire-framework-server-v0.29.0) - 2026-11-19

### Added

- tell clients when local edits have reached a peer
- *(sapphire-framework-server)* fs.* and journal.* on the current workspace, with undo

## [0.28.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.27.1...sapphire-framework-server-v0.28.0) - 2026-11-06

### Added

- *(update)* [**breaking**] install only releases signed with sapphire-turtle's key

## [0.27.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.27.0...sapphire-framework-server-v0.27.1) - 2026-11-04

### Other

- update Cargo.toml dependencies

## [0.27.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.26.1...sapphire-framework-server-v0.27.0) - 2026-11-04

### Changed

- *(deps)* [**breaking**] corundum 0.9, whose Windows service needs no administrator ([#408](https://github.com/sapphire-turtle/sapphire-framework/pull/408))

## [0.26.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.25.0...sapphire-framework-server-v0.26.0) - 2026-11-03

### Added

- *(workspace)* [**breaking**] default the workspace to <data dir>/workspaces/default, not the cwd

## [0.25.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.24.1...sapphire-framework-server-v0.25.0) - 2026-11-02

### Added

- *(gui)* gui::package, a desktop app as a Velopack package

## [0.23.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.22.0...sapphire-framework-server-v0.23.0) - 2026-10-28

### Other

- update Cargo.lock dependencies

## [0.22.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.21.0...sapphire-framework-server-v0.22.0) - 2026-10-25

### Added

- *(bridge)* the theme's settings, workgroup-wide and overridable ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(settings)* a rejected batch names its keys on the wire ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* AppSettings::validate is told where the files are ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(bridge-api)* [**breaking**] drop StatusResult::config_dry_run; bridge-api goes to 3.0 ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* [**breaking**] <app> config, and dispatch takes the app's settings and build function ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* server.restart rebuilds the app server in place ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* the app server answers config.*, merged with the bridge's ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* the app server's settings, in config.toml ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(settings)* check-only batches, a setting's process, and dry_run on the wire ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* [**breaking**] the app's bridge commands go through the app server ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* a relayed bridge.restart returns once the new bridge is connected ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* relay the bridge's client-facing methods ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(embed, retrieve)* quantize the local model, embed images, ANN search
- let applications add metrics of their own
- count IPC connections, re-index runs and sync sessions
- report workspace, sync, embedding and update state as gauges
- serve Prometheus metrics at /metrics when server.toml turns them on
- [**breaking**] move [mcp] http to [http.mcp] enabled in server.toml
- host the bridge and an app server in-process

### Fixed

- *(settings)* a TOML parse error names the line, never quotes the file ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* a failed restart is logged; build makes a fresh SyncRuntime ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* workspace settings follow the selection and sync ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* offline config can repair a file the server refuses ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* config.toml is shared with the application's own config ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* update, service and mcp go on past unreadable settings ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* the relay has the sync runtime try a new bridge now ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* the relay passes on a bridge's refusal to connect ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- bound the scrape, render re-index durations as a histogram, zero stale embedding gauges

### Other

- *(server)* wait for the handshake before checking the migrated files ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* compare against the canonical path, which Windows runners spell with long names ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* accept Windows' verbatim paths where the config tests look for a file name ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* rustfmt the relay's sync-link restart test ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* cover the workgroup section of workspace show ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(server)* wait for the HTTP listener in the metrics tests
- say /metrics is the one route without a token

## [0.21.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.20.0...sapphire-framework-server-v0.21.0) - 2026-10-16

### Fixed

- *(server)* wait for a replica store that is still closing on re-enable
- *(server)* take a still-open replica back when a workspace is re-enabled
- *(server)* scan a workspace when sync is enabled

## [0.20.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.19.0...sapphire-framework-server-v0.20.0) - 2026-10-14

### Added

- [**breaking**] print the help on a bare invocation instead of starting the server
- *(server)* let an application read the runtime sync_via_bridge mounts ([#250](https://github.com/sapphire-turtle/sapphire-framework/pull/250))
- *(server)* an app's update also updates sapphire-bridge
- verified self-update for app CLIs and sapphire-bridge
- *(server)* look for newer releases and show them in status and the GUI

### Fixed

- map a workgroup workspace without writing config.toml first
- *(server)* pick the newest release by tag prefix, not releases/latest

### Other

- Merge pull request #266 from sapphire-turtle/refactor/single-workspace-cleanup
- deprecate client-side workspace selection and the old registry
- Merge remote-tracking branch 'origin/main' into feat/bare-invocation-help
- Merge pull request #254 from sapphire-turtle/fix/workspace-init-sync
- *(update)* drop minisign; trust the GitHub release over HTTPS

## [0.19.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.18.0...sapphire-framework-server-v0.19.0) - 2026-10-14

### Added

- *(server)* reconnect to sapphire-bridge on its own ([#244](https://github.com/sapphire-turtle/sapphire-framework/pull/244))

### Fixed

- *(server,session)* push what a new live session's peer missed while it started
- *(server)* wait for the aborted sync loops before shutdown returns
- *(ipc,server)* a probe during startup no longer strands a server; stop background sync work on shutdown ([#235](https://github.com/sapphire-turtle/sapphire-framework/pull/235))

## [0.18.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.17.0...sapphire-framework-server-v0.18.0) - 2026-10-13

### Added

- *(cli)* `workspace select --sync` and `workspace sync enable|disable|status`

## [0.17.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.16.0...sapphire-framework-server-v0.17.0) - 2026-10-13

### Added

- *(mcp)* shared MCP tools over stdio and HTTP /mcp

## [0.16.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-v0.15.0...sapphire-framework-server-v0.16.0) - 2026-10-12

### Added

- move or remove the current workspace from the GUI and CLI

### Fixed

- *(server)* end background dials with the server
- *(server)* answer sync.enable without waiting on offline peers
- *(server)* match watcher events under a root's resolved path too

### Other

- Merge pull request #230 from sapphire-turtle/fix/sync-enable-offline-peer
- Merge pull request #226 from sapphire-turtle/ci/test-release-platforms
- *(server)* delete the host tests' scratch tree under the env lock
