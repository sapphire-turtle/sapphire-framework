# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-registry-v0.32.0...sapphire-framework-registry-v0.32.1) - 2027-01-02

### Fixed

- *(registry)* keep the io::Error kind on a record that cannot be read

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace
- *(registry)* gate the Error import with the tests that use it
- *(registry)* keep the chmod-based io tests off windows

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-registry-v0.30.1...sapphire-framework-registry-v0.31.0) - 2026-12-09

### Added

- device rename across the protocol, registry, bridge, GUI and CLI

### Other

- rustfmt the device-rename edits

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-registry-v0.29.2...sapphire-framework-registry-v0.30.0) - 2026-12-03

### Added

- *(server)* [**breaking**] the app server is the sync node ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-registry-v0.28.0...sapphire-framework-registry-v0.29.0) - 2026-11-19

### Other

- [**breaking**] timestamps are jiff's, not chrono's
