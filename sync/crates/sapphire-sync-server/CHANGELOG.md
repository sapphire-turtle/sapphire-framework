# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-server-v0.32.0...sapphire-sync-server-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace
- Merge pull request #487 from sapphire-turtle/maintain/sapphire-framework-483-poll-until-diagnostics
- *(sync)* one polling loop, and a peer report taken after the deadline
- *(sync)* pin the deadline diagnostics' message ([#483](https://github.com/sapphire-turtle/sapphire-framework/pull/483))
- *(test)* deadline diagnostics, per-wait timeout, bounded peer report + message tests
- *(sync)* a propagation deadline that says what it saw ([#483](https://github.com/sapphire-turtle/sapphire-framework/pull/483))

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-sync-server-v0.29.2...sapphire-sync-server-v0.30.0) - 2026-12-03

### Added

- [**breaking**] nothing the apps use reaches the bridge any more ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server is the sync node ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

### Other

- lift the peer layer out of the bridge into sapphire-framework-net ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
