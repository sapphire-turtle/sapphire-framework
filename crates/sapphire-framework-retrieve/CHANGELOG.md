# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-retrieve-v0.32.0...sapphire-framework-retrieve-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-retrieve-v0.29.2...sapphire-framework-retrieve-v0.30.0) - 2026-12-03

### Added

- *(server)* [**breaking**] the app server embeds, and owns net.* and embed.* ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

### Other

- *(deps)* take the open dependabot bumps together

## [0.23.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-retrieve-v0.22.0...sapphire-framework-retrieve-v0.23.0) - 2026-10-28

### Fixed

- *(deps)* tantivy 0.27, for zstd 0.14

## [0.22.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-retrieve-v0.21.0...sapphire-framework-retrieve-v0.22.0) - 2026-10-25

### Added

- *(embed, retrieve)* quantize the local model, embed images, ANN search

### Other

- *(retrieve)* give the index build time while a larger build holds rayon's pool
