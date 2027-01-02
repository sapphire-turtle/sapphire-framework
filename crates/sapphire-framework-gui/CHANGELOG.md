# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [0.32.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.32.0...sapphire-framework-gui-v0.32.1) - 2027-01-02

### Other

- *(changelog)* name the sapphire-framework workspace, not sapphire-workspace

## [0.32.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.31.0...sapphire-framework-gui-v0.32.0) - 2026-12-25

### Fixed

- *(gui)* PackageState::Failed is a struct variant in corundum 0.13.3
- *(gui)* final review for #337 — ws_tag after tab resolution, sent-workspace error routing
- *(gui)* review round 3 for #337 — the outcome clears the sent workspace's secrets
- *(gui)* review round 2 for #337 — per-workspace secret ids, dirty-dot test
- *(gui)* review round 1 for #337 — sent workspace, per-ws widget ids, error clearing
- *(gui)* a workspace draft follows its workspace ([#337](https://github.com/sapphire-turtle/sapphire-framework/pull/337))

### Other

- *(deps)* bump the cargo group across 1 directory with 13 updates
- Merge pull request #463 from sapphire-turtle/release-plz/2026-12-06T04-26-57Z
- *(gui)* drop duplicated comment and test cruft from #337 cleanup
- *(gui)* draw the B frame in the #337 secret-clear test

## [0.31.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.30.1...sapphire-framework-gui-v0.31.0) - 2026-12-09

### Added

- device rename across the protocol, registry, bridge, GUI and CLI

### Other

- rustfmt the device-rename edits

## [0.30.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.30.0...sapphire-framework-gui-v0.30.1) - 2026-12-05

### Other

- update Cargo.toml dependencies

## [0.30.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.29.2...sapphire-framework-gui-v0.30.0) - 2026-12-03

### Added

- *(gui)* [**breaking**] the window talks to its app server alone ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server embeds, and owns net.* and embed.* ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))
- *(server)* [**breaking**] the app server is the sync node ([#442](https://github.com/sapphire-turtle/sapphire-framework/pull/442))

### Other

- *(gui)* stop the server over its endpoint, not by aborting its task

## [0.29.2](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.29.1...sapphire-framework-gui-v0.29.2) - 2026-11-21

### Fixed

- *(sapphire-bridge)* update an AppImage in place, with corundum-framework 0.13.1

## [0.29.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.29.0...sapphire-framework-gui-v0.29.1) - 2026-11-20

### Added

- *(gui)* show on the status bar whether edits have reached a peer
- *(gui)* the framework client hears when edits reach a peer
- *(gui)* a model of whether this device's edits have reached a peer

### Fixed

- *(gui)* subscribe to the server's events at every refresh

## [0.29.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.28.0...sapphire-framework-gui-v0.29.0) - 2026-11-19

### Added

- *(sapphire-framework-gui)* WorkspaceExplorer and Settings › History, over the app server's IPC

### Fixed

- *(gui)* the explorer test's listener is mut on Windows

### Other

- [**breaking**] timestamps are jiff's, not chrono's

## [0.28.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.27.1...sapphire-framework-gui-v0.28.0) - 2026-11-06

### Added

- *(update)* [**breaking**] install only releases signed with sapphire-turtle's key

### Fixed

- *(gui)* About offers the app-menu entry, so an AppImage gets its icon

### Other

- Merge origin/main into feat/update-signature
- *(deps)* [**breaking**] corundum-framework 0.11

## [0.27.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.27.0...sapphire-framework-gui-v0.27.1) - 2026-11-04

### Fixed

- *(deps)* corundum 0.9.1, so a Windows update installs and restarts the app

## [0.27.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.26.1...sapphire-framework-gui-v0.27.0) - 2026-11-04

### Fixed

- *(deps)* [**breaking**] corundum 0.9, whose Windows service needs no administrator ([#408](https://github.com/sapphire-turtle/sapphire-framework/pull/408))

## [0.26.1](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.26.0...sapphire-framework-gui-v0.26.1) - 2026-11-03

### Fixed

- *(gui)* verify updates with the organization's new minisign key ([#406](https://github.com/sapphire-turtle/sapphire-framework/pull/406))

## [0.26.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.25.0...sapphire-framework-gui-v0.26.0) - 2026-11-03

### Added

- [**breaking**] corundum 0.8, the desktop packages on cargo-packager ([#403](https://github.com/sapphire-turtle/sapphire-framework/pull/403))
- *(workspace)* [**breaking**] default the workspace to <data dir>/workspaces/default, not the cwd

### Other

- *(gui)* failed_is_an_error on what update reports, not through a check

## [0.25.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.24.1...sapphire-framework-gui-v0.25.0) - 2026-11-02

### Added

- *(gui)* gui::package, a desktop app as a Velopack package

## [0.23.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.22.0...sapphire-framework-gui-v0.23.0) - 2026-10-28

### Added

- *(sapphire-framework-gui)* [**breaking**] the side pane in the shell, ShellApp, and corundum's pickers

## [0.22.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.21.0...sapphire-framework-gui-v0.22.0) - 2026-10-25

### Added

- *(gui)* keep the theme and the language in effect on the device
- *(sapphire-framework-gui)* [**breaking**] follow and edit the language as the bridge's gui.locale
- *(sapphire-framework-gui)* translate the appearance and settings pages
- *(sapphire-framework-gui)* re-export the tr! macro
- *(sapphire-framework-gui)* choose the language on the Appearance page
- *(sapphire-framework-gui)* [**breaking**] every screen string is translated
- *(sapphire-framework-gui)* [**breaking**] translations; the view models return messages
- *(gui)* store the accent as a Tint: gui.theme.accent ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(corundum-gui)* [**breaking**] shell labels are message ids, translated when drawn
- *(gui)* [**breaking**] the framework saves the theme; deprecate the app-side API ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(gui)* the Appearance page writes the theme per scope ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(gui)* install the theme the settings hold, and follow it ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(gui)* the theme's settings as ThemeSettings and back ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(gui)* the client's poll reads the theme's settings ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(gui)* [**breaking**] settings pages from the schema; Embedding edits through its section ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* settings widgets, pages and the restart banner ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* the model behind the settings pages ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* load, write and restart settings through the client ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(sapphire-framework-gui)* Appearance page for the theme
- *(gui)* [**breaking**] reach the bridge through the app server ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(embed, retrieve)* quantize the local model, embed images, ANN search
- *(gui)* host an app on Android
- *(gui)* a read-only file browser with text preview
- host the bridge and an app server in-process
- *(gui)* let apps put action buttons on the Shell's rail

### Fixed

- *(sapphire-framework-gui)* unset only the device's own appearance keys, merge same-frame writes
- *(sapphire-framework-gui)* call the Configuration page 詳細設定 in Japanese
- Japanese wording (full-width parentheses, About, Set, show folder)
- *(gui)* keep a written theme on the page until the reload; read the rest when one key is unreadable ([#327](https://github.com/sapphire-turtle/sapphire-framework/pull/327))
- *(gui)* clear a written secret's undo state at once; keep a drafted unset ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* keep an unset Int's text field while it is typed into ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* forget a typed secret's undo history, and tie errors to their place ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* load the settings concurrently, and isolate the settings tests ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* keep the renderer's start-up line in a phone's log
- *(gui)* keep the app connection when only the bridge refused ([#314](https://github.com/sapphire-turtle/sapphire-framework/pull/314))
- *(gui)* one start per process, no JNI local leaks, no stale refocus text
- *(gui)* typing, the system bars and the activity on Android
- *(gui)* file browser icons from egui's icon font

### Other

- take the app directories and the settings screen from corundum-framework
- move corundum-gui to sapphire-turtle/corundum-framework
- Merge remote-tracking branch 'origin/main' into feat/corundum-i18n
- Merge remote-tracking branch 'origin/main' into feat/theme-sync
- Merge remote-tracking branch 'origin/main' into feat/gui-settings
- Merge origin/main into feat/gui-settings
- Merge remote-tracking branch 'origin/main' into feat/theme-sync
- Merge remote-tracking branch 'origin/main' into feat/corundum-android
- *(gui)* run the phone's window through corundum-gui ([#326](https://github.com/sapphire-turtle/sapphire-framework/pull/326))
- *(sapphire-framework-gui)* take status colours from the theme
- *(gui)* open the window through corundum-gui
- Merge remote-tracking branch 'origin/main' into feat/corundum-gui
- *(gui)* pin the same-frame About and the narrow footer click; run mobile CI on dependency bumps ([#318](https://github.com/sapphire-turtle/sapphire-framework/pull/318))
- *(gui)* build Shell, fonts and icons on corundum-gui ([#318](https://github.com/sapphire-turtle/sapphire-framework/pull/318))
- Merge pull request #288 from sapphire-turtle/feat/mobile-android
- *(deps)* Bump fontdb from 0.23.0 to 0.24.0

## [0.21.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.20.0...sapphire-framework-gui-v0.21.0) - 2026-10-16

### Added

- *(gui)* a window frame for every app — Shell, Settings and Health
- *(gui)* start a desktop app's window with `app::run` (eframe feature)

## [0.20.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.19.0...sapphire-framework-gui-v0.20.0) - 2026-10-14

### Added

- *(server)* look for newer releases and show them in status and the GUI

### Fixed

- map a workgroup workspace without writing config.toml first

### Other

- deprecate client-side workspace selection and the old registry

## [0.16.0](https://github.com/sapphire-turtle/sapphire-framework/compare/sapphire-framework-gui-v0.15.0...sapphire-framework-gui-v0.16.0) - 2026-10-12

### Added

- move or remove the current workspace from the GUI and CLI

## [0.14.0](https://github.com/fluo10/sapphire-framework/compare/sapphire-framework-gui-v0.13.0...sapphire-framework-gui-v0.14.0) - 2026-09-08

### Added

- *(gui)* shared sapphire-framework-gui crate — WorkspaceManager ([#86](https://github.com/fluo10/sapphire-framework/pull/86))

### Other

- *(release)* resume publishing at 0.13.0, with every crate in the framework group ([#123](https://github.com/fluo10/sapphire-framework/pull/123))
- *(deps)* Bump rfd from 0.15.4 to 0.17.2 ([#120](https://github.com/fluo10/sapphire-framework/pull/120))
- *(deps)* Update egui requirement from 0.34 to 0.36
- *(deps)* land the actionable dependabot updates, and get CI green first ([#107](https://github.com/fluo10/sapphire-framework/pull/107))
