# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [10.0.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v10.0.0...sapphire-framework-server-api-v10.0.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [9.0.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v8.0.0...sapphire-framework-server-api-v9.0.0) - 2026-12-03

### Added

- *(server)* [**breaking**] the app server embeds, and owns net.* and embed.* ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [7.0.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v6.0.1...sapphire-framework-server-api-v7.0.0) - 2026-11-19

### Added

- tell clients when local edits have reached a peer

## [6.0.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v6.0.0...sapphire-framework-server-api-v6.0.1) - 2026-11-03

### Changed

- `WORKSPACE_INIT`'s doc: `workspace.init` creates the folder when it is missing (#398). The API is unchanged; the breaking change of that release is the command line's default directory, not this crate's.

## [5.0.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v4.2.0...sapphire-framework-server-api-v5.0.0) - 2026-10-25

### Added

- *(server)* server.restart rebuilds the app server in place ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(bridge-api)* the relay's not-running code and a relayed BridgeClient ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))

## [4.2.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v4.1.0...sapphire-framework-server-api-v4.2.0) - 2026-10-14

### Added

- *(server)* look for newer releases and show them in status and the GUI

### Other

- deprecate client-side workspace selection and the old registry

## [4.1.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-server-api-v4.0.0...sapphire-framework-server-api-v4.1.0) - 2026-10-12

### Added

- move or remove the current workspace from the GUI and CLI
