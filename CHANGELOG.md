# Changelog

All notable changes to the sapphire-framework workspace are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [Unreleased]

### Removed
- `sapphire-framework-service` is gone (#390, step 4 of #381). It re-exported `corundum-framework-service` for one release, and 0.32.0 was that release; nothing in the organisation depended on it. Depend on `corundum-framework-service` directly, or on the facade's `service` feature (`sapphire_framework::service`), which points at it. The legacy macOS labels (`net.fireturtle.sapphire.<app>`, `net.sapphire-turtle.<app>`) are still moved by `service install`, `uninstall` and `status`, through `ServiceSpec::legacy_labels`.

## [0.32.0] - 2026-12-25

This heading also covers 0.30.0, 0.30.1 and 0.31.0, which went out without one. `sapphire-framework-gui` 0.30.1 and 0.31.0 no longer compile from crates.io with a fresh dependency resolution: they use egui 0.37, and corundum-framework 0.13.3, which their requirement accepts, uses egui 0.38. Move to this release. The API crates' wire versions are `sapphire-framework-bridge-api` 5.0.0, `sapphire-framework-server-api` 10.0.0 and `sapphire-sync-api` 1.0.2.

### Breaking
- `WorkspaceState::sync` is `sync_full` (#478). The full re-index method is renamed so it is not confusable with `sync_retrieve` (the mtime/size incremental refresh). Callers must update; no deprecated shim is provided.

- egui and eframe 0.38 (were 0.37): `sapphire-framework-gui` re-exports both, and they moved with corundum-framework 0.13.3, which raised its own egui to 0.38. Apps must use 0.38 as well — taking the re-exports (`sapphire_framework_gui::egui`) is the safe way. Two egui majors in one graph fail to compile, in the 0.37 half (#117). No default visuals changed between the two; the scroll bar's hover fade is now egui's own animation.
- The bridge's embedded relay is gone (#316): the `embedded-relay` feature of `sapphire-framework-bridge` and `sapphire-bridge-headless`, `EmbeddedRelay`, `EmbeddedRelayConfig`, `TlsConfig` and `NetConfig::embedded_relay`. It was read but never started. A host that wants its own relay runs iroh's `iroh-relay`; a `[net.embedded_relay]` table left in `config.toml` is ignored.
- `sapphire-framework-bridge`: `NetConfig::load` is `net::load`, and `IrohTransport::new_with_relays` is `iroh::bind_for_workgroup`. The other names the crate re-exports from its peer layer stay where they were.
- The peer layer's ALPNs hang off a protocol prefix (`Protocols`, #442 step 2): `<prefix>/pair/1`, `<prefix>/hello/1`, `<prefix>/ws/2`, each on one shared connection, with no single-stream fallback. The bridge speaks the prefix `sapphire`, so its Hello moves from `sapphire/hello/2` to `sapphire/hello/1` and its pairing and data ALPNs stay; a bridge of 0.29 and one of this release do not greet each other. `PAIR_ALPN`, `HELLO_ALPN` and `peer::ALPN` are gone, `IrohTransport::new` takes the `Protocols`, `open_hello` and `Inbound::Hello` carry the workspace a Hello is about, and `Ticket::workgroup_id` and `JoinResponse::Admitted { workgroup_id, workgroup_name }` are `group_id` and `group_name`.
- App servers sync on their own (#442, step 2): `SyncRuntime` runs over a `Node` — this app's endpoint, the device ledgers of the workspaces it syncs (`{root}/.{app}/devices/`), pairing, Hello and the election — instead of a bridge connection. Removed with that: `SyncRuntime::connecting`, `with_connector`, `connect`, `keep_connected`, `is_connected`, `workspaces`, `place`, `AppServer::sync_via_bridge`, `sync.map` (`SYNC_MAP`, `SyncMapParams`) and `workspace init --remote-workspace`. `SyncRuntime::new` takes the context and a node; `this_device`, `peers` and `is_primary` take the workspace and answer locally. The MCP tool `device_list` lists the workspace's ledger (`device.list`), not the bridge's peers. `BridgeConnector` moved to `relay` (the relayed pages still reach the bridge until step 4). `PeerInfo`, `PeersResult` and `WorkspaceRoles` are `sapphire-framework-server-api`'s.

- The app server embeds (#442, step 3), not the bridge. `sapphire-framework-bridge-embed` is `sapphire-framework-embed`, the facade's feature and module `bridge-embed` / `bridge_embed` are `embed`, and `factory::factory()` is for `AppServer::embed_factory`. `BridgeEmbedder`, `WorkspaceState::refresh_embedder_at` and `SyncRuntime::with_bridge_endpoint` are gone: a workspace embeds with the source its server gives it (`WorkspaceState::set_embed_source`), and without one searches its full text. The bridge binaries no longer embed.
- `net.discovery`, `net.relays`, `net.use_default_relays` and `embed.*` are the app server's settings, at `<config dir>/config.toml` and `{root}/.<app>/config.toml` (`embed.remote.key` in `<config dir>/secrets/`). An application may not declare `net` or `embed` names, and `config.*` no longer reads or writes the bridge's. What was set on the bridge does not carry over.
- The local model is cached in Hugging Face's cache (`HF_HUB_CACHE`, `HF_HOME/hub`, else `~/.cache/huggingface/hub`; the app's own on a phone) unless `embed.cache_dir` says otherwise. Files in the bridge's old cache (`<cache dir>/sapphire-bridge/models`) are not read; delete them, or point `embed.cache_dir` there.
- The GUI talks to its app server alone (#442, step 4). `FrameworkClient`'s `Snapshot` is `{ server, fetched }`; the app server's `ServerState` carries the ledger (`devices`, `device.list`), `peers` (`sync.peers`), `embed` (`embed.info`) and the window's settings (`gui`). Removed: `ClientMode`, `BridgePages`, `BridgeState`, `ServiceTarget`, `Endpoints::bridge`, `ServiceExes::bridge`, `ClientConfig::bridge_only`, `Settings::for_bridge`, `Settings::with_package`, `Settings::open_page`, `PackageAbout::new`, the `bridge_window` module (`run_bridge`), `views::bridge_summary`, `views::WorkgroupView`, `platform::bridge_desktop_exe*`, `health::bridge_needed` and `Health::of_bridge`. `Command::WorkgroupCreate`, `WorkgroupJoin` and `WorkspaceMap` are gone; `Command::WorkspaceJoin` and `DeviceRestore` are new; `ServiceInstall` and `Restart` take no target. `JoinDialog` is on the Workspaces page and sends `WorkspaceJoin`. `mobile::start_services` takes the server's builder alone and starts no bridge; `prepare_dirs` no longer sets `SAPPHIRE_BRIDGE_DIR`; the `mobile` features drop `sapphire-framework-bridge`.
- `sapphire-bridge-desktop` (Sapphire Bridge's window and package) is gone, ahead of the rest of the bridge: nothing in the apps links to it any more. `sapphire-bridge` (headless) still builds until step 6.
- `gui.theme.*` and `gui.locale` are the app server's settings (#442, step 4): the workspace's (`{root}/.<app>/config.toml`, synced), which a device may override in `<config dir>/config.toml`. The Appearance page's tabs are the workspace's and the device's. What was set on the bridge does not carry over. `config.*` is the app server's alone: the relay (`BridgeConnector`, `AppServer::bridge_connector`, the relayed `bridge.*` and `embed.settings` methods) is gone, `<app> config` loses `--workgroup`, and `workspace show` no longer lists the workgroup's workspaces. `sync::testing::StubBridge` is gone.

- What only the apps still reached the bridge through is gone (#442, step 5): the MCP tool `workgroup_show` (with `ToolContext::bridge` and `mcp::Error::Bridge`), `update_bridge` and `update --no-bridge` (`AppUpdateArgs::no_bridge`): an app's `update` updates the app alone. The facade's `native` no longer takes `bridge`. sapphire-sync syncs on its own and its package no longer updates a bridge.

### Added

- `workspace sync status` prints the primary and secondary device, and `device list` marks them, while a server runs.
- Settings › Devices lists the workspace's ledger with each device's connection, roles and priority, retires and restores devices, and shows an invite's ticket as a QR code too. Settings › Network is the `Network` section's page. Settings › Embedding says what the app server embeds with (`embed.info`), above the `Embedding` section's page. Settings › Workspace joins a workspace with a ticket.
- `AppServer::embed_factory` and `embed_provider`, `EmbedProvider`, `EmbedFactory`, `EmbedConfig`; `embed.info` on the app server (`EMBED_INFO`).
- `AppServer::p2p` (feature `p2p`, in the facade's `native` and `mobile`): sync over this app's own iroh endpoint, its key at `<data dir>/node.key`, bound when the server starts serving. `AppServer::sync_on(node)` syncs on a node a host builds, such as a test's loopback one.
- `workspace join <ticket> [dir] [--name NAME | --as NAME]` and `workspace.join` (`WORKSPACE_JOIN`): pair with a member and place its workspace here; `--as` re-pairs as an existing device, keeping its id. `device list | invite | retire | restore | set` and `device.*`: the current workspace's ledger, on its files when no server runs (but `invite`). `sync.peers` (`SYNC_PEERS`): its devices and roles. `Devices::restore` in the registry; `Invites::create_for`, `group_of`, `pairing::read_join`, `answer_join`, `reject_join` and `JoinRequest::claim` in the peer layer.
- `AppContext::protocol_prefix_override` and `protocol_prefix()` (#442): the prefix of an app's sync ALPNs, the app name unless overridden, checked at compile time for a `static` context.
- `device import-workgroup [--workgroup ID] [--bridge-dir DIR]` (feature `p2p`), the one-time move off the bridge (#442): with the server stopped, it copies the bridge workgroup's device ledger (ids, names, priorities, retirements) into the current workspace's `.<app>/devices/`, keeps only this device's node id (now the app's) and drops the app's rows from the bridge's `routes.toml`. The other devices then re-pair with `workspace join <ticket> --as <name>`. It goes one release after the bridge.
- The device ledger's home in the workspace, `.<app>/devices/` (`DEVICES_DIR`): file tools may not change it (`Error::ProtectedPath`, as for `.<app>/api_keys/`), and sync keeps no conflict copies there — the newest record wins, as under `.<app>/embedded/`.
- `sapphire-framework-net`, the peer layer lifted out of the bridge (#442, step 1): the transport (`PeerTransport`, `IrohTransport` behind the `iroh` feature, the loopback behind `test-util`), pairing and invites, Hello, the primary-device election, availability tiers and the relay merge (`merge_relays`). `pairing::admit` takes the ledger and the group's id and name (`Group`) rather than a workgroup. No wire format changes.

### Changed

- A device of strictly higher ledger priority takes the primary role back when it returns. Availability and id still never preempt, and the secondary role stays where it is.

### Fixed

- Settings: a draft typed on the Workspace tab stays with its workspace, so Apply after a workspace switch no longer writes it into the other one (#337).
- The move of `keys.toml` to the data directory covers the server's, the desktop's and the command line's files, whichever starts first (#276).

## [0.29.1] - 2026-11-20

The API crates' wire versions are unchanged (`sapphire-framework-bridge-api` 4.0.0, `sapphire-framework-server-api` 7.0.0, `sapphire-sync-api` 1.0.2).

### Added

- The window's status bar says whether this device's edits have reached another device, so it is clear when the computer can be closed: "Syncing…" while an edit is on its way, "Not sent — no peer connected" when no device can take it (or sync is paused), and "Synced to *device* · HH:MM" once every edit has arrived. Narrow, with no status bar, the health dot carries a ring while an edit has not left. Shown only for a synced workspace. `Settings::delivery` and `FrameworkClient::last_delivered` give apps the same state (`Delivery`, `Delivered`); the client follows the app server's `workspace.event`s for `SyncDelivered`.

## [0.29.0] - 2026-11-19

`sapphire-framework-server-api` moves to 7.0.0 (the IPC handshake's API version 7); `sapphire-framework-bridge-api` 4.0.0 and `sapphire-sync-api` 1.0.2 are unchanged. Apps move to jiff with this release: the framework's timestamps are `jiff::Timestamp`, and corundum-framework is 0.13.0.

### Breaking
- `WorkspaceState::sync` is `sync_full` (#478). The full re-index method is renamed so it is not confusable with `sync_retrieve` (the mtime/size incremental refresh). Callers must update; no deprecated shim is provided.

- `sapphire-framework-server-api`: a new `BackendEvent` variant, `SyncDelivered`, and new `SyncStatusResult` fields, `pending_delivery` and `acknowledging_peers` (see below). An app that matches `BackendEvent` exhaustively or writes a `SyncStatusResult` literal adds them. Its major (the IPC handshake's API version) moves to 7 with the release.
- Timestamps are jiff's, not chrono's, which is unmaintained (RUSTSEC-2026-0543). `sapphire-framework-registry`'s `Device` and `ExternalDevice` (`created_at`, `rotated_at`, `retired_at`) and `sapphire-framework-bridge`'s `Ticket`, `Invite` (`expires_at`, `used_at`), `StatusFile` (`started_at`) and `PeerStatus` (`last_seen`) hold a `jiff::Timestamp` where they held a `chrono::DateTime<Utc>`. Files and tickets written before read as they did, and an older device reads the new ones: both write RFC 3339 in UTC.
- corundum-framework 0.13.0, on jiff too: `corundum_framework_keys::Key` and `KeyInfo` hold `jiff::Timestamp`s, and `corundum_framework_gui::datetime` is alumina-datetime 0.3.

### Added

- An app can tell the user when an edit has left the device, so they know it is safe to put the computer to sleep. Once every edit this device made to a synced workspace has reached at least one peer — applied there and its content written — the app server publishes `BackendEvent::SyncDelivered`, naming that peer, to its subscribers; `sync.status` says whether an edit is still pending (`pending_delivery`) and how many connected peers can confirm one (`acknowledging_peers`).
  - Live sessions acknowledge what they are pushed: the session `Hello` says `acks`, and a peer that does answers each applied `Live` batch with `Ack` (`LiveSession::acknowledged`, `LiveSession::peer_acknowledges`). A peer from an earlier release confirms an edit only at its next session's exchange. The session format stays 2, so older and newer peers still sync.

## [0.28.0] - 2026-11-06

The API crates' wire versions are unchanged (`sapphire-framework-bridge-api` 4.0.0, `sapphire-framework-server-api` 6.0.1, `sapphire-sync-api` 1.0.2). **Sign the apps' releases before moving them to this one:** `update` refuses a release file without a `<file>.sig` from sapphire-turtle's key (sapphire-turtle/.github `release-binary.yml` with `sign: true`, v1.3.0).

### Breaking
- `WorkspaceState::sync` is `sync_full` (#478). The full re-index method is renamed so it is not confusable with `sync_retrieve` (the mtime/size incremental refresh). Callers must update; no deprecated shim is provided.

- corundum-framework 0.11.0, whose `LauncherSpec` (re-exported as `sapphire_framework_gui::package::LauncherSpec`) has a new field, `macos_icon_svg`: the macOS app bundle's icon, `None` to keep `icon_svg`. An app that writes a `LauncherSpec` adds it.
- `update` installs only a release file signed with sapphire-turtle's minisign key, and corundum-framework-update is the updater (#402). `sapphire-framework-update` is now corundum-framework-update, re-exported, with the key (`UPDATE_PUBKEY`, also `gui::package::UPDATE_PUBKEY`). Before it replaces the binary, `update` downloads `<file>.sig` from the same release and checks that the signature is the key's and is for that file name; a release without one, or with a signature that does not match, is not installed. It also checks the download against the SHA-256 GitHub reports for the file.
  - `AppServer::releases` gives an application's `ReleaseSource` the key, unless it names its own (`ReleaseSource::pubkey`). An application's release workflow must sign its files: sapphire-turtle/.github's `release-binary.yml` with `sign: true` and `secrets: inherit` (v1.3.0). Until it does, its `update` refuses the new releases.
  - The bridge's and sapphire-sync's bare binaries (`-headless-` and `-desktop-`) are signed from this release on. A bridge or sapphire-sync at 0.27.x or earlier does not check signatures, so it updates to this release as before.
  - corundum's `update` also tells a binary inside a desktop package (`InstallMethod::Package`) or a store package that the package updates it, rather than replacing the file.

### Added

- On macOS, the app bundle Sapphire Bridge and Sapphire Sync put in `~/Applications` when added to the app menu has the mark on the brand's tile, as the packages' icns, rather than the bare mark on the system's plate.

### Fixed

- The bridge raises its soft limit on open files to the hard one at start (corundum's `limits::raise_open_files`, capped at `kern.maxfilesperproc` on macOS). Started by launchd it had 256, which a network change after waking from sleep used up, and with none left iroh's interface watcher crashed the process (#419).
- An app run from its AppImage shows its icon in GNOME's dock and taskbar once it is added to the app menu from Settings › About, which now has the row that adds the entry or takes it out (Sapphire Bridge's window too). The window writes no app-menu entry of its own in an AppImage, and without one GNOME has nothing to match the window to, but no About page offered the row.

### Changed

- corundum-framework 0.10.0 (then 0.11.0, above). About's install rows are corundum's `settings::AboutRows`, so the package's updates are drawn first, then the service, the command line and the app-menu entry.
- `PackageAbout::new`, `PackageAbout::for_app` and `Settings::with_package` take the window's `egui::Context` first: the app-menu row reads the spec the window was given there (`AppOptions::launcher`).

## [0.27.1] - 2026-11-04

### Fixed

- On Windows, updating Sapphire Bridge or Sapphire Sync from its window (the "Restart" button) installs the update and starts the app again; the app only closed, it did not come back and was not updated. corundum-framework 0.9.1 starts the PowerShell that runs the installer with a console of its own (sapphire-turtle/corundum-framework#109). An app at 0.27.0 or earlier still hits the bug when it applies this update: install 0.27.1 by hand once, from its `_x64-setup.exe`.

## [0.27.0] - 2026-11-04

The API crates' wire versions are unchanged (`sapphire-framework-bridge-api` 4.0.0, `sapphire-framework-server-api` 6.0.1, `sapphire-sync-api` 1.0.2).

### Changed

- **Breaking:** corundum-framework 0.9 (from 0.8), whose types the framework hands to apps (`gui::package::LauncherSpec`, `PackageSpec`, …): an app that depends on a corundum crate itself moves to 0.9 with the framework.

### Fixed

- On Windows, installing an app's service (the first start's "keep the app server running", or `service install`) no longer fails with "access is denied" for an app installed for the current user: the logon task is now for the installing user's own logon, which needs no administrator (sapphire-turtle/corundum-framework#105).

## [0.26.1] - 2026-11-03

### Fixed

- Desktop apps verify updates with sapphire-turtle's new minisign key (`gui::package::UPDATE_PUBKEY`, key ID F4A73F39AA17C8EB) (#406). The first key could not sign, so 0.26.0 shipped no installers or update feeds for Sapphire Bridge and Sapphire Sync; 0.26.1 is the first release that carries them.

## [0.26.0] - 2026-11-03

The API crates' wire versions are unchanged (`sapphire-framework-bridge-api` 4.0.0, `sapphire-framework-server-api` 6.0.1, `sapphire-sync-api` 1.0.2).

### Changed (Breaking)

- `workspace init` and `select` without a directory use the app's default workspace, `<data dir>/workspaces/default`, not the current directory; pass `.` for the old behaviour. `workspace.init` creates a missing folder, the Workspace screen offers "Create a workspace" when there is none, and on a phone new workspaces go under `<data dir>/workspaces` (`mobile::workspaces_dir` is deprecated) (#398).

### Changed

- sapphire-sync, the framework's reference app, is now part of this repository, under `sync/` (#394), with its history. Its crates (`sapphire-sync-headless`, `-desktop`, `-cli`, `-server`, `-core`) are versioned and released with the framework, under the same `v{version}` tag; `sapphire-sync-api` keeps its own version. Its license is the framework's, `MIT OR Apache-2.0` (the desktop app was GPL-3.0-or-later with an App Store exception). Its own code uses the framework through the `sapphire-framework` facade alone, which CI checks.
- **Breaking:** the desktop packages of Sapphire Bridge and Sapphire Sync move from Velopack to cargo-packager (#403, sapphire-turtle/corundum-framework#103), on corundum 0.8. Each release carries, per app, an installer per OS (`<package>_<version>_x64-setup.exe`, `_aarch64.dmg`, `_x86_64.AppImage`), each signed with sapphire-turtle's minisign key, and the update feed `<app>-latest.json`; an installed app checks the signature against the public key it is built with (`gui::package::UPDATE_PUBKEY`) before it installs an update. The `velopack` feature of the desktop crates is `package`. A bridge installed with Velopack (0.25.0 or earlier) does not see this update: uninstall it and install the new one; its settings and identity stay.

## [0.25.0] - 2026-11-02

The API crates are unchanged (`sapphire-framework-bridge-api` 4.0.0, `sapphire-framework-server-api` 6.0.0).

### Added

- `gui::package` (the `package` feature of `sapphire-framework`, `sapphire-framework-gui`'s `package`): a desktop app as a Velopack package, as Sapphire Bridge is (#357). An `AppPackage` names the package, its GitHub releases and the app server's service. `AppOptions::package` makes `app::run` take the window's single-instance lock, start the package's updater, show the first run (whether to keep the app server running in the background, Yes by default) before the app on its first start, and hand About's rows to the app (`AppSetup::package_about` → `Settings::with_package_about`). `AppPackage::update` is `update` on the command line in the package.
- `AppOptions::launcher`: the window's id, icon and app-menu entry (corundum's `LauncherSpec`).
- `gui::app::install_logging`, for an app's `main` to log what it runs before the window (the package's start).
- `server::app_service_spec` (what `AppServer::service_spec` returns, without an `AppServer`) and `server::update_bridge` (a package updates the bridge before its own update ends the process).

### Changed (Breaking)

- `gui::app::AppSetup` has a new public field, `package_about` (with the `package` feature): code that builds an `AppSetup` with a struct literal must add it. Apps only receive one from `app::run`, so they are unaffected.

### Changed

- Sapphire Bridge's package uses the same `gui::package` pieces; it behaves as before.

## [0.24.1] - 2026-11-02

### Fixed

- `sapphire-bridge`'s release files were named after the command (`sapphire-bridge-<os>-<arch>`) instead of the package, as `sapphire-bridge-desktop-*` and the apps' `<app>-headless-*` are. They are `sapphire-bridge-headless-<os>-<arch>` now; the command is still `sapphire-bridge`. `update`, `cargo binstall` and the install scripts look for that name, and the install scripts fall back to the old one for older releases. `update` on a bridge of 0.24.0 or earlier installed from the releases cannot find the new file: run the install script once more.

## [0.24.0] - 2026-11-02

The API crates are released with it: `sapphire-framework-bridge-api` 4.0.0 and `sapphire-framework-server-api` 6.0.0. 0.23.0 went out without a heading here; its changes are in the per-crate CHANGELOGs. **Update `sapphire-bridge` and the apps together:** an app on 0.23 checks HTTP tokens with `external_device.authenticate`, which a 0.24 bridge no longer answers, so its HTTP clients get 401 until the app is updated too.

### Added

- **Sapphire Bridge's own window** (#363, #386). New binary `sapphire-bridge-desktop` (not on crates.io): bare it opens the window (`--page status|workgroup|devices|embedding|appearance|logs|about`, which also switches an open window to that page); given a subcommand it runs `sapphire-bridge`'s, so a service can run `sapphire-bridge-desktop serve`. The window (`app::run_bridge`, `Settings::for_bridge`, `ClientMode::BridgeOnly`) has Status, Workgroup, Devices, Embedding, Appearance, Logs and About, plus the bridge's settings pages. Desktop apps link to it: Settings › Sync becomes Workspace, API keys and a Sapphire Bridge summary whose buttons open the window (`BridgePages::Linked`, `app::run`'s default); phones keep the pages in the app (`InApp`).
- **Sapphire Bridge as a Velopack package** (#363, #389): a Setup.exe, a `.pkg` and an AppImage per release (package id `sapphire-bridge-desktop`), with a first-run question about running in the background, Service / command line / Updates rows in About, and `sapphire-bridge update` through the package's updater. On Windows the window has no console, and `sapphire-bridge.exe` on `Path` is a small console program that forwards to it. See `docs/release-checklist-bridge.md`. The window has Sapphire Bridge's icon and app id outside a package too (`BridgeWindowOptions::launcher`, corundum's `LauncherSpec`); the icon is `bridge/desktop/assets/app-icon.svg`.
- **API keys in the workspace** (#364, #384): HTTP clients authenticate with keys kept in the served workspace, `<root>/.<app>/api_keys/<id>.toml`, which sync with it, so no bridge or workgroup is needed. The store and its Settings page are corundum-framework's `corundum-framework-keys` and `KeysPage`. `<app> api-key list|add|retire|restore|rotate` works on the workspace's files with or without a running server; Settings › API keys in the GUI. Each app server imports the workgroup's external devices once, keeping their ids and hashes, so existing tokens keep working. `WorkspaceState`'s write methods refuse `.<app>/api_keys/` (`Error::ProtectedPath`).
- **Key profiles** (#388, corundum-framework 0.7): every key has one profile. The framework's are `read-only`, `read-write` and `admin` (`KeyProfiles::standard()`); an app with its own passes them with `AppServer::key_profiles(..)` and `Settings::with_key_profiles(..)`. A read-only key may call only `/mcp` tools marked `readOnlyHint` and only `GET` / `HEAD` / `OPTIONS` on an app's routes; anything else, and a key whose profile the app no longer offers, gets 403. `admin` allows what `read-write` does for now. `Authenticated` carries `profile` and `access`. A read-only key still sees the write tools in `tools/list`.
- An application declares its own top-level settings names beside `<app>.` (`AppSettings::names()`), so an existing `config.toml` registers without moving under `[<app>]` (#359, #372). The framework's names are `sapphire_bridge_api::settings::SERVER_NAMES`.
- Switchable HTTP endpoints (#368, #373): `AppSettings::http_endpoints()` declares them, `AppServer::http_endpoint(name, routes)` gives their routes, and `http.<name>.enabled` (off by default, on a restart) serves them at `/<name>` behind the same token as `/mcp`.
- A desktop window registers its own executable as the app server (`ServiceExes::single_binary()`, `$APPIMAGE` inside an AppImage), so "Install & start service" works from a single-binary desktop package (#376, #377, #380).

### Changed

- **Breaking:** keys that existed before this release become **read-only**: clients that write over HTTP (MCP write tools, POSTs to an app's routes) get 403 until they get a new key, `<app> api-key add <name> --profile read-write`. `<app> api-key add` requires `--profile`. Keys without a profile are given `read-only` once, before the store is read.
- **Breaking:** API keys are per workspace (and so per app); a key's `apps` list is gone. `<app> external-device` is a hidden alias of `<app> api-key` for this release; `sapphire-bridge external-device` and the bridge's `external_device.*` methods are removed (`sapphire-framework-bridge-api` 4.0.0). `sapphire-framework-keys`: `BridgeVerifier`, `CACHE_TTL` and `Verdict::Unavailable` removed, `Verdict::Forbidden` added, `Authenticated::id` is corundum's `KeyId`; an unconfigured `protect` answers 401 (was 503).
- **Breaking:** the apps' `workgroup`, `device` and `embedding` subcommands are removed (`FrameworkCommand`'s variants, the server's `WorkgroupCommand` / `DeviceCommand`): use `sapphire-bridge`. `config` still reaches the bridge's settings. `sapphire-framework-gui`: `ClientConfig` gains `mode` and `bridge_pages`, `Endpoints` gains `bridge`; `ExternalDeviceList`, `BridgeState::external_devices`, `Command::ExternalDevice` and `CommandOutput::Token` are removed.
- **Breaking:** the crate `sapphire-bridge` is now `sapphire-bridge-headless` (`cargo binstall sapphire-bridge-headless`); the command and the release files keep the name `sapphire-bridge`. The crate `sapphire-bridge` stops at 0.23.
- **Breaking:** OS services go through `corundum-framework-service` (#381, #387). The macOS LaunchAgent label is `org.sapphire-turtle.<app>` (#385, after `net.sapphire-turtle.<app>` in #375); agents under `net.fireturtle.sapphire.<app>` or `net.sapphire-turtle.<app>` are moved by `service install`, `uninstall` and `status`. systemd units and Windows tasks keep their names. `ServiceSpec` gains `legacy_labels`.
- **Breaking**, Windows only (#365, #382): settings and data move from `%APPDATA%` (Roaming) to `%LOCALAPPDATA%\<app>`, the cache to `%LOCALAPPDATA%\<app>\cache`, on the first start of any of the app's processes; the bridge's directory likewise.
- corundum-framework 0.3 → 0.7 (its own breaking changes: `PackageSpec.services`, `store::Stored` fields, `first_run::PageAction::Finish`, key profiles in `KeyStore::add`, `KeyCommand::run`, `LocalKeys::new` and `require_key`).
- The package runtime prints only its failures: `velopack=error,corundum_framework_package=warn` (`PACKAGE_LOG_FILTER`) is in the default console filters of the apps, the bridge and the bridge window (#366).
- The install scripts install the CLI only and skip an app whose desktop package is installed (#367, #378); on Windows the package is found at `%LOCALAPPDATA%\<app>-desktop`.
- The shared CI workflows moved to [sapphire-turtle/.github](https://github.com/sapphire-turtle/.github) (#352, #369, #371).

### Deprecated

- `sapphire-framework-service` is a re-export of `corundum-framework-service` for this release (#390 removes it); depend on `corundum-framework-service` or `sapphire_framework::service`.
- `sapphire-registry`'s `ExternalDevices`, read only by the API key import.

## [0.22.0] - 2026-10-25

This section also holds the changes released in 0.20.0 and 0.21.0, which went out without a heading here. The API crates are released with it: `sapphire-framework-bridge-api` 3.0.0 and `sapphire-framework-server-api` 5.0.0 (bridge-api 2.4.0 was yanked: its new fields on exhaustive structs broke the published `sapphire-framework-bridge` 0.21.0). **Update `sapphire-bridge` and the apps together:** an older bridge fails the handshake.

### Added

- The theme is saved in the settings registry and synced across the workgroup (#327). The bridge owns five new keys in the workgroup scope, each overridable per device and applied live: `gui.theme.preference` (`system` / `light` / `dark`), `gui.theme.contrast` (`low` / `medium` / `high`), `gui.theme.accent` (`default`, one of the theme's colours by name, or `custom`) and a custom accent's `gui.theme.accent_hue` (0–360) and `gui.theme.accent_chroma` (0–250, thousandths). `Shell` installs the effective theme and follows it when it changes, whether it was changed on another device, from `<app> config set` or on the Appearance page. The Appearance page has Workgroup and Device tabs when there is a workgroup and saves each change at once; the Device tab shows which values come from the workgroup and has a "Use the workgroup's" button. `gui` is a reserved top-level name. `sapphire-framework-bridge-api` minor: `settings::gui` (`THEME_PREFERENCE`, `THEME_CONTRAST`, `THEME_ACCENT`, `THEME_ACCENT_HUE`, `THEME_ACCENT_CHROMA`, `ACCENT_CHOICES`, `THEME_KEYS`). `BridgeState.gui` (`GuiValues`) on the GUI client.
  **Upgrade every device's `sapphire-bridge` before changing the theme:** a change writes a `[gui]` table into the workgroup's synced `config.toml`, and an older bridge rejects every settings write while that table is there.
- The GUI's settings pages (#314, part 4). `Settings` builds one page per schema section from `config.schema` with no knowledge of particular keys: a widget per kind, a password field for a secret that never shows the stored value, a tab per scope (device, workgroup, workspace) and, for a key set in another scope, where its value comes from. Edits are a draft per tab, written as one batch by Apply; a rejection shows under the field it names. No settings error message, in the GUI or from either CLI, quotes the rejected value or the file's text: it names the key or the line and column, and what is wrong. A banner lists the settings that wait for a restart, with a Restart button for the bridge and for the app server. `Command::{ConfigLoad, ConfigWrite, Restart}` and `CommandOutput::{Config, Written}` on the client, `ConfigState` for the loaded schema and values.
- `sapphire-framework-bridge-api` minor: `ConfigFieldError { key, message }` and `ConfigFieldErrors` (`from_data` / `to_data` / `lines`). A rejected `config.set` / `config.unset` carries them in `RpcError.data`, from the bridge and from the app server alike; `sapphire-framework-bridge-client` reads them back with `ConfigFieldErrorsExt::from_rpc`. `<app> config` and `sapphire-bridge config` print each as `{key}: {message}`. `Scope` and `Process` implement `PartialOrd` and `Ord` (`Process` also `Hash`).
- `corundum-framework-gui` (#318), the look shared with asteria, lives in its own repository, [sapphire-turtle/corundum-framework](https://github.com/sapphire-turtle/corundum-framework), with its history (it was `crates/corundum-gui` here): the shell and rail, the theme and tint picker, the system CJK fallback font, the Lucide icons, the desktop and Android windows, and the translations below. `sapphire-framework-gui` depends on its 0.2.0 release on crates.io.
- The theme and the language in effect are kept on the device too (#347), in corundum's store (`corundum.toml` in the app's config directory). `app::run` and `mobile::run_android` install them before the first frame, so an app opens in the look last applied rather than in the defaults until the bridge answers, and keeps it while the bridge is down. `Settings::follow_theme` applies the bridge's values through corundum's `look::apply`, which saves them; a preview on the Appearance page is not saved. A change of the theme or of the language from the bridge now applies both together. A bridge without `gui.locale` leaves the language last applied.
- Translations (#329). Every screen of `sapphire-framework-gui` and corundum's components is in English and Japanese, looked up through Fluent (`tr!`, re-exported with corundum's `i18n`; apps register their own `.ftl` files with `i18n::register`) and switched live. The language is the bridge's new `gui.locale` (`system`, or a language tag such as `ja`), stored like the theme: workgroup scope, overridable per device, applied live, and chosen on the Appearance page's tabs. An older bridge that does not know the key leaves the language as it is; the theme still syncs. `sapphire-framework-bridge-api` minor: `settings::gui::LOCALE`.
- MCP `subscriptions/listen` (#270), the 2026-07-28 protocol's only way for a server to reach a client outside a request. `FrameworkServer` answers it (it was -32601) and advertises `tools.listChanged`. An application announces a change with `ToolContext::notify_tool_list_changed`, `notify_resource_list_changed` or `notify_resource_updated(uri)`, which reach every subscription that accepted it, over stdio and HTTP alike. `sapphire-framework-mcp`: `Subscriptions` says what a handler offers (`Subscriptions::new().resource(uri)`) and gives both its capabilities (`server_info`) and its accepted filter (`accept`); `mcp::listen` holds a subscription open. An application's own handler gets this by returning `subs.server_info(&ctx)` from `get_info` and delegating `accepted_subscription_filter` and `listen` (see the crate docs); `mcp::server_info` still advertises no `listChanged`, so a handler that does not delegate promises nothing it refuses. A subscription that falls behind is told everything it accepted once. Notifying one client alone is left to the application, which writes its own `listen`.
- Settings registry (#314). `sapphire-bridge config list|get|set|unset` read and write the bridge's settings by key (`net.wake_on_sync`, `embed.local.model`, `embed.remote.endpoint`, ...). `--device` / `--workgroup` choose the file (default: each key's own); `list --show-origin` says where a value comes from. A secret (`embed.remote.key`) is given as a lone key and read from a prompt or, with `--stdin`, standard input, never from the command line, and is never printed. A batch is validated in full before anything is written, and the edit keeps the file's comments. Some keys take effect only after a restart; `set` / `unset` say so, and `--restart` restarts the bridge and waits for it. New `sapphire-bridge restart` restarts the running bridge in place.
- `sapphire-framework-bridge-api` 2.x minor: IPC `config.schema`, `config.list`, `config.get`, `config.set`, `config.unset` and `bridge.restart`. The settings schema and value types live in its new `settings` module (re-exported at the root). New crate `sapphire-framework-settings` (the registry, scope files and resolution).
- Image search (#306, the image part of #291): PNG, JPEG, WebP and GIF files up to 20 MiB are indexed, one document each, and the local model embeds them into the same space as text, so a text query finds them. An image's document is its file name (for full-text search) and the hash of its bytes; its vector is keyed by that hash in the synced vector files, like a text's. Search results for an image have an empty snippet. The remote (OpenAI-compatible) slot stays text-only: with it, images wait for a device whose bridge embeds them. Video and audio are not embedded. `sapphire-framework-retrieve`: `Document::kind` (`DocKind::Text` / `DocKind::Image { content_hash }`), `Embedder::images` and `Embedder::embed_images` (defaults: unsupported), and `VectorSource` methods take a `Content` (text, or an image's hash) in place of the text. `sapphire-framework-bridge-api` 2.4.0: `embed.embed_images` (`EMBED_IMAGES`, `EmbedImagesParams` with base64 images) and `EmbedModelInfo::images`; `EmbedProvider::embed_images` in the bridge, `BridgeClient::embed_images`, `EmbedService::embed_images` and `Embed::embed_images` in `sapphire-framework-bridge-embed`.
- Quantization of the local embedding model (#307): `embed.local.qtype` (`qtype` under `[embed.local]` in the device's `<bridge dir>/config.toml`, or `sapphire-bridge config set embed.local.qtype=q8_0`) — `f32`, `f16` (the default), `q8_0` or `q4_k` — sets how this device holds the model's weights. They are converted while loading, from the same download, and the type is no part of the model's identity, so devices with different types share vectors. Measured on 2B, 8 cores: `f32` 6.9 GB resident (text tower), `f16` 3.5 GB at the same speed and 1.00000 cosine similarity to `f32`, `q8_0` 1.9 GB at 0.9985, `q4_k` 1.1 GB at about 0.85. The quantized types are slower than `f16` even in a build for AVX2 CPUs (eight 500-token texts: 52 s at `f16`, 157 s at `q8_0`, 120 s at `q4_k`), and in a default x86_64 build candle runs them on scalar code (906 s at `q8_0`): the bridge warns when one is set on such a build. On aarch64 candle's quantized kernels always use NEON. `embedding show` prints the type. `sapphire-framework-bridge-api` 2.4.0: `QType` (`QType::FAST_QUANTIZED`), `DeviceSettings::local_qtype`, `EmbedSettingsResult::local_qtype` (the type in effect); `EmbedConfig::Local::qtype` in the bridge; `EmbedService::local` and `LocalQwen::load` take it.
- Approximate nearest-neighbour search (#306): from 10 000 vectors, `RedbStore` searches an in-memory HNSW index (`instant-distance`), built on a background thread from the stored vectors and never saved. Until it is ready, and for a search with a folder, the search stays exact; vectors added or removed after the build are searched exactly next to the index, and a tenth of them changed rebuilds it.
- Prometheus metrics: `[http.metrics] enabled = true` in `server.toml` serves `GET /metrics` on the HTTP listener (feature `metrics`), the one route not behind an external device's token. It reports process metrics, `sapphire_build_info`, workspace/sync/embedding/update state, IPC connections, re-index runs and sync sessions, and carries no identifiers. Applications add their own with `sapphire_framework::metrics` and `AppServer::metrics_collector`.
- Update check: `AppServer::releases(ReleaseSource::github(owner, repo))` has the server look for the application's newest release, once at start and once a day after. It picks the highest non-draft, non-prerelease release tagged `<prefix><version>` (`ReleaseSource::tag_prefix`, default `v`), so a repository that also tags other binaries (`cli-v…`, `desktop-v…`) works. `status` prints `update: <version> is available (<url>)`, `up to date`, or why the check failed, and `restart: needed` when the installed CLI is newer than the running server, whether or not the check is on. The GUI's banner shows a newer release with a link to its notes. `[update] check = false` in `server.toml` turns the check off. `sapphire-framework-server-api` 4.x: `SERVER_UPDATE` (`server.update`), `UpdateStatus`, `ReleaseInfo`; a server without the method is read as "nothing known". `ServerConfig` gains `update: UpdateConfig`, so a struct literal of it needs `..ServerConfig::default()`.
- `update` command, in every app's CLI (`FrameworkCommand::Update`) and in `sapphire-bridge`: replace the running executable with the newest release. New crate `sapphire-framework-update`. It installs only a newer version, never a downgrade. The file it installs is this platform's `<asset>-<os>-<arch>[.exe]` (`ReleaseSource::asset`) of that release, downloaded over HTTPS from GitHub; releases are not separately signed. It declines to replace a binary installed by `cargo install` (and says to run `cargo install <crate> --locked`, `ReleaseSource::cargo_crate`) or by a package manager. `--check` only reports; `-y` skips the confirmation. Restarting the service stays with the user.
- An app's `update` also updates the bridge: after the app itself, it runs the `sapphire-bridge` on `PATH` with `update` and the same `--check` / `--yes`, so the bridge checks its own version and install method. `--no-bridge` leaves the bridge alone. No bridge on `PATH` is skipped; a bridge too old to have `update` is reported with where to download one. The exit code is the worse of the two. `FrameworkCommand::Update` now carries `AppUpdateArgs` (`update: UpdateArgs`, `no_bridge`).
- `AppServer::sync_runtime()` (#250): the runtime `sync` or `sync_via_bridge` set, for an application's own code that reads sync state — status rows, placement — so it can use `sync_via_bridge()` rather than building a runtime of its own to keep one. `SyncRuntime::this_device()` (this host's device id, once the bridge has told it; never asks) and `SyncRuntime::peers()` (the workgroup's devices and roles, from the bridge, `Error::BridgeDisconnected` while it is away), so an application no longer opens a bridge connection of its own to learn which device it is. `sapphire-framework-server::sync` re-exports `PeersResult` and `PeerInfo`.
- `WorkspaceState::read_bytes` / `write_bytes` (#294): read and write a file's raw bytes, for binary content such as images or audio. `write_bytes` behaves like `write_file` (creates parent directories, updates the index); content that is not UTF-8 is synced but not indexed.
- Bridge relay (#314, part 3a): the app server relays the bridge's client-facing methods under their own names, so an application's CLI and GUI talk only to their app server. Relayed: `bridge.status`, `bridge.peers`, `bridge.workspaces`, `bridge.workgroup_create`, `bridge.invite`, `bridge.join`, `bridge.device_retire`, `bridge.device_priority_set`, `embed.settings`, `embed.model_set`, `embed.device_set`, `embed.key_set`, `embed.key_clear`, `external_device.*` (except `authenticate`), `config.*` and `bridge.restart` (`sapphire_framework_bridge_api::RELAYED`; `NOT_RELAYED` lists the rest, which answer `method not found`). Params and results pass through unchanged and are never logged. The relay uses the sync runtime's bridge connection, or makes its own on the first relayed call and again after it drops. A relayed `bridge.restart` returns once the app server is connected to the new bridge (30 s at most).
- `sapphire-framework-bridge-api`: `BRIDGE_NOT_RUNNING` (-32001), the error the relay answers with when no bridge is running or the connection drops mid-call, with `RELAYED` and `NOT_RELAYED`. `BridgeClient::relayed` makes a client over an app-server connection that turns it back into `NotRunning`, so messages do not change; `BridgeClient::call_raw` sends a method with raw params. `AppServer::bridge_connector` sets how the relay reaches the bridge when there is no sync runtime. `sapphire-framework-server-api` re-exports bridge-api as `bridge`.
- The app's own settings (#314, part 3b). An application registers its keys with `serve_restarting(ctx, owner, build)` (`owner` is an `AppSettings`, `()` for none; `build` gets a `Settings` handle and returns the `AppServer`). `Settings::get` / `get_as` read the effective value, and `changed()` fires when a `Live` key changes — by a write, a switch to another workspace, or a change sync or an edit makes to the workspace's file. `AppSettings::validate(files, staged)` checks the edited files as a whole; `AppFiles` says where they are (`device()`, `workspace()`). The framework's own keys are `http.listen`, `http.allowed_hosts`, `http.mcp.enabled`, `http.metrics.enabled` and `update.check`. The device file is `<config dir>/config.toml` — the application's own config file too: the framework checks only `[http]` and `[update]` (and the app's table through its `validate`), leaves every other table alone, and a write changes only the keys it names, keeping the rest of the file, its comments and its permissions. The workspace file is `{root}/.{app}/config.toml`, and secrets `<config dir>/secrets/<key>` (0600, never synced). Values are never logged, and a file that does not parse is reported by line and column, never quoted.
- `<app> config list|get|set|unset` (`FrameworkCommand::Config(AppConfigCommand)`, with `AppScopeFlags`: `--device`, `--workgroup`, `--workspace`) covers the bridge's, the framework's and the app's keys through one endpoint. `--restart` restarts what the change needs, the bridge and/or the app server. With no app server running it edits the framework's and the app's keys in their files directly, even in a file that keeps the server from starting (`list` and `get` then warn why), so the file can be repaired; a bridge key then fails with a message naming `sapphire-bridge config`.
- `server.restart` (`SERVER_RESTART` in `sapphire-framework-server-api`): the app server rebuilds itself in place on the same IPC listeners, keeping its pid and instance lock, so a `Restart` setting takes effect without leaving the process. A server started with `AppServer::run()` answers with an error.
- `BridgeClient::config_check_set` / `config_check_unset` and `sapphire-framework-settings`' `check`: a `config.set` / `config.unset` batch checked without writing (see `dry_run` below).

### Changed

- **Breaking**, corundum-framework takes over what it now provides (#318). `sapphire_workspace::dirs` is now corundum-framework-platform's `dirs` module (`config_dir`, `data_dir`, `cache_dir`, `AppDirs`), no longer the `dirs` crate. The app directories come from `corundum-framework-platform`'s `dirs` instead of the `dirs` crate, in `sapphire-framework-workspace` (`AppContext::init`), `sapphire-framework-ipc` (the runtime directory), `sapphire-framework-bridge` (the bridge's directory) and `sapphire-bridge` (the model cache): the same directories on the desktops, the sandbox's on iOS and Android. `sapphire-framework-gui`'s `Settings` lays its list and pages out with corundum's `SettingsLayout`, the Appearance page is corundum's `AppearancePage` over the bridge's settings, and the settings pages' scope tabs are corundum's `scope_tabs`; `SettingsSection` is corundum's trait, re-exported, which adds `dirty` (default `false`) to mark a page with unsaved changes. egui and eframe 0.37 (were 0.36): apps must use 0.37 as well. corundum-framework 0.1.0 comes from crates.io.
- **Breaking**, `sapphire-framework-gui` (#329): `SettingsSection::label` takes the `egui::Context`; `Badge::label`, `move_target`, `new_target_ok`, `embedding_status`, `LocalForm::parse`, `RemoteForm::parse`, `list_dir` and `read_preview` return a `Message` (an id and arguments, translated when drawn) instead of English text. corundum's `Destination` / `Action` labels are message ids.
- **Breaking:** (`sapphire-framework-gui`) `Outcome.result`'s error side is a `CommandError { message, fields }` instead of a `String`, so a rejected write keeps the keys it names. `Command::Embedding`, `LocalForm` and `RemoteForm` are removed: the Embedding screen shows its status and edits through its settings section (#314), `EmbeddingView::ui` returns nothing and `on_outcome` is gone.
- `sapphire-framework-gui`'s `app::run` opens its window through corundum-framework-gui's `window`, and its `mobile` feature the phone's window through `window::run_android` (#326) (no API change). Without its `eframe` feature, sapphire-framework-gui no longer pulls eframe in through corundum-gui. The renderer's startup line ("wgpu renderer ready") now logs under the `corundum_gui` target, which the desktop's and the phone's default filters include; so does the line naming the system CJK font, which the desktop now prints by default.

- `sapphire-framework-gui` builds its `Shell`, `fonts` and `icons` on `corundum-framework-gui` (#318). Its public API is unchanged: `fonts`, `icons`, `Destination`, `Action` and `COMPACT_WIDTH` are re-exported from there, and `Shell` keeps Settings at the rail's foot with the health dot beside it. It no longer depends on `fontdb`, `ttf-parser` or `egui_extras` directly.
- **Breaking:** the bridge's settings move into one `config.toml` per scope: `<bridge dir>/config.toml` (`[net]`, `[embed]`) for this device and `root/config.toml` of the workgroup for what it shares. `net.toml` and `embedding.toml` are gone, and `[embedded_relay]` is now `[net.embedded_relay]`. The bridge directory becomes format 2 and migrates on first start (a CLI command or `serve`), keeping the old files as `net.toml.v1` / `embedding.toml.v1`. The workgroup's synced files are migrated by the first upgraded device, so **every device of a workgroup must be upgraded together**: a device still on format 1 does not read the new files. The API key stays in its own owner-only `embedding.key`. **Restart the bridge right after upgrading** (`sapphire-bridge restart`, or restart its service): the first command of the new CLI migrates the files under a bridge still running the old version, which then stops embedding until it is restarted.
- **Breaking:** on a host that has joined a workgroup, the workgroup's `[embed]` settings win even if empty: format 1 let a host without a `root/embedding.toml` use its own `[models]`, format 2 does not. To keep a joined device's models, the migration promotes its own `[models]` into the workgroup's `root/config.toml` when the workgroup is itself still in format 1 (it has no `root/config.toml` yet) and has no `root/embedding.toml`. A workgroup another device has already migrated gets nothing: a `root/config.toml` without `[embed]` there means its models were cleared. A host without a workgroup keeps its models in its own `config.toml`.
- `sapphire-framework-bridge-embed` no longer depends on fastembed (or ONNX Runtime): the Qwen3-VL text model, its vision tower and the image preprocessing are ported from fastembed 7.1.1 into its `qwen3vl` module, with every linear layer behind candle's `QMatMul`. At `f32` the text vectors are bit-for-bit the same as before.
- Indexing: `.png`, `.jpg`, `.jpeg`, `.webp` and `.gif` files are documents now (see image search above), so an `IndexHook` also sees them. `WorkspaceState::write_bytes` indexes an image it writes.
- `workspace init --sync --remote-workspace=<name|id> [dir]` brings a workspace the workgroup already has to this host, replacing `workspace map <name|id> [dir]`, which is gone (`WorkspaceCommand::Map` removed; `WorkspaceCommand::Init` gains `remote_workspace`). The server resolves the name, so the CLI no longer asks the bridge first.
- `sync.map` makes the directory's marker itself when it has none, and writes no `config.toml`. The GUI's "Bring to this host…" no longer calls `workspace.init` first.
- `sapphire-bridge` with no subcommand prints the help instead of starting the bridge; start it with `sapphire-bridge serve` (the installed service unit already names `serve`). `BridgeCommand` and `FrameworkCommand` no longer implement `Default`, so an app CLI that started its server on a bare invocation with `unwrap_or_default()` no longer compiles: make the subcommand required and add `#[command(arg_required_else_help = true)]` to print the help instead.
- `workspace init` (`workspace.init`) no longer writes a `[workspace.<id>]` registry entry into the marker's `config.toml`, and `workspace move` no longer rewrites one (#217). It keyed the apps' `--workspace <id>` selectors, which went with the server serving one workspace. `WorkspaceInitResult::workspace_id` stays — still the root's directory name, slugified — but nothing keys by it. The first `sync.map` of a directory still deletes a `config.toml` an older `init` left holding nothing but `[workspace]`.
- **Breaking:** `server.toml`'s `[mcp] http` moved to `[http.mcp] enabled`; a file that still has `[mcp]` fails to load and says where the setting went. `ServerConfig::mcp` and `McpConfig` are gone; `HttpConfig` gains `mcp: HttpMcpConfig` and `metrics: HttpMetricsConfig`.
- **Breaking:** the app's `workgroup`, `device`, `embedding`, `external-device` and `workspace show` go through the app server (#314), so they need it running and fail with `no {app} server is running` otherwise; they no longer connect to the bridge. `WorkgroupCommand::dispatch` and `DeviceCommand::dispatch` take the app and its version (`(app, version)`) to reach the server. `sapphire-framework-gui`'s `Endpoints` loses `bridge`: the GUI keeps one connection, to its app server, and with none running shows the bridge row as "the {app} server is not running". `sapphire-bridge`'s own CLI is unchanged.
- **Breaking:** `sapphire-framework-server-api` depends on `sapphire-framework-bridge-api`, so its major follows bridge-api's.
- **Breaking:** the app server's settings move from `<config dir>/server.toml` to `<config dir>/config.toml`, laid out as before (`[http]`, `[http.mcp]`, `[http.metrics]`, `[update]`). The first start writes `server.toml`'s text to `config.toml` — or, where the application already keeps a `config.toml`, merges `server.toml`'s tables into it, a key already there winning with a warning naming it — and renames `server.toml` to `server.toml.v1`. `ServerConfig::load`, `load_for_app` and `path_for_app` are gone (`ServerConfig` is built from the settings; `AppServer::config` still overrides it) and `SERVER_CONFIG_FILE` is now `"config.toml"`. A file with the old `[mcp]` table still fails and says where the setting went.
- **Breaking:** `FrameworkCommand::dispatch(self, ctx, owner, build, version)` replaces `dispatch(self, server, version)`: it takes the app's `AppContext`, its `AppSettings` owner and a function that builds the `AppServer`, so `serve` can restart in place and `config` can work offline. `update`, `service` and `mcp` warn and use the defaults when the settings cannot be read, so a broken file never locks the user out of fixing it.
- **Breaking:** `sapphire-framework-bridge-api` gains fields on exhaustive structs — `ConfigSetParams::dry_run`, `ConfigUnsetParams::dry_run` (check the batch without writing it, so one that mixes bridge and app-server keys is checked on both sides before either writes) and `SettingDef::process` (`Process { Bridge, App }`: which process a key's restart applies to, so a client can say `restart required: sapphire-bridge` or `{app} server` per key of `pending_restart`) — so its next release is a major (3.0), and the handshake's API version moves with it: **the bridge and the apps must be updated together**, an older bridge failing the handshake. `sapphire-framework-server-api` follows (it re-exports bridge-api).
- **Breaking:** the five `config.*` methods are answered by the app server, which merges its own keys with the bridge's, rather than relayed; they leave `sapphire_framework_bridge_api::RELAYED` (and join the new `ANSWERED_BY_APP_SERVER`). Their params and results are unchanged for a client.

### Deprecated

- `sapphire-framework-gui`'s `Settings::with_theme` (now does nothing), `Settings::take_theme_changed` and `Shell::take_theme_changed` (now always `None`) (#327): the framework saves the theme itself. They go in the next breaking release.
- `WorkspaceArgs` (the global `--workspace-dir` and its aliases `--journal-dir` / `--ledger-dir` / `--data-dir`), `Workspace::resolve` and `app_dirs::workspace_dir_env_var` (#227). A client command runs against the workspace the server serves, chosen with `workspace select` and kept in `workspace.toml`, so naming a directory on the client side picks nothing; apps stop flattening `WorkspaceArgs` into their CLI. `serve` takes no workspace option either: `workspace.toml` stays the one place the choice comes from.
- `sapphire-framework-backend`'s `WorkspaceRegistry`, `WorkspaceEntry`, `WorkspaceSelection`, `WorkspaceLocator`, `WorkspaceSource` and `DEFAULT_ID`, and `sapphire-framework-gui`'s `WorkspaceManager`, `WorkspaceHost` and `WorkspaceAction` (#217): they choose among several workspaces on the client side. Use `IpcBackend` and, in a GUI, `views::WorkspacePicker` with `Command::WorkspaceSelect`. All of these go once the apps have moved off them.

### Fixed

- On Windows, a named-pipe listener whose `accept` was cancelled dropped its waiting pipe instance, so until the next `accept` the endpoint did not exist and a connecting client was told nothing was running (#314). `accept` is now cancel-safe: the waiting instance is kept until a client connects to it, so a server between the rounds of an in-place restart stays reachable.
- `WorkspaceState::on_file_updated` (and so `write_file` / `append_file`) failed with `InvalidData` on a file whose content is not UTF-8 (#293). Such a file is now not indexed, and a document it left from earlier text content is removed; `on_file_updated_with_hook` does the same without invoking the hook.
- Bringing a workspace to a new host lost the application's settings (#253): `workspace init` wrote a `config.toml` holding only the `[workspace]` registry, and when the workspace's own `config.toml` arrived it was saved as a conflict copy, leaving the registry-only one in place (sapphire-ledger: "is not a ledger yet"). Mapping no longer writes one, and the first `sync.map` of a directory deletes a `config.toml` that holds nothing but `[workspace]` before syncing starts.
- Writing the workspace registry (`workspace init`, `workspace move`) dropped every other key of the marker's `config.toml`, such as `schema_version` (#253), and overwrote a file that did not parse. It now replaces only the `workspace` table, and a file that does not parse is an error and left as it is.

## [0.19.0] - 2026-10-14

### Added

- `AppServer::sync_via_bridge()` (#244): the server reaches the host's `sapphire-bridge` itself, and reaches it again whenever it is lost — a bridge that starts after the server, or restarts under it. `run` makes the first attempt: no bridge running is not fatal, any other failure (a bridge of another API version) still stops the start. Applications replace their own `BridgeClient::connect` / `SyncRuntime::new` / `AppServer::sync` branch in `serve` with this one call. The pieces underneath: `SyncRuntime::connecting` with a `BridgeConnector` (`standard`, `at`, or `new` from a closure), `SyncRuntime::connect` / `keep_connected` / `is_connected`, and `with_connector` for a runtime built with `SyncRuntime::new`. `sapphire-framework-ipc`: `Client::closed`. `sapphire-framework-bridge-client`: `BridgeClient::is_closed` / `closed`.

### Fixed

- A server that started without a bridge, or whose bridge restarted, never synced again until it was restarted itself (#244), and answered `sync.map` / `enable` / `disable` / `status` with `no such method`. With `sync_via_bridge` the `sync.*` methods are always served; while the bridge is away they answer `Error::BridgeDisconnected` ("not connected to sapphire-bridge; this server reconnects on its own…"), and `sync.status` reports `bridge_available: false`. A workspace asked to sync meanwhile — `sync.enable`, or the selected workspace coming back on start — is reported as enabled and starts syncing once the bridge is back; one already synced is registered again, and the announcement loop follows the new connection.
- The bridge announces a peer's stream that arrived while its app server was not connected once that server registers (#244). Such a stream was parked with a ticket nobody ever heard of, so the peer's dial hung until the ticket expired: after a bridge started before its app server reconnected, a peer that dials this host waited about a minute before syncing.
- A commit made while a live session was starting — after its exchange, before it joined the session table — reached that peer only with the next commit: no fan-out carried it, and no dial either, since the peer counted as caught up. A new live session now pushes what the peer has not seen as soon as it joins. `LiveSession::peer_vv` starts from the peer's `Hello` merged with what the exchange sent, so that push holds only the commits made since.

- A server could become unreachable for good when a client probed its endpoint at the wrong moment (#235). `probe` read a socket file nobody answered on as a dead server's leftover and unlinked it — but a server answers nobody for a moment while it starts (binding creates the file before the socket listens), and on macOS a live server whose listen queue is full refuses connections too. The server then went on listening on a path nobody could reach: "never started listening" in CI, mostly on macOS. `sapphire-framework-ipc`'s `probe` no longer removes anything; `bind` clears a dead server's file itself, binds under a private staging name and hard-links the listening socket into place, so the path appears only once it accepts connections. A second server for a served endpoint still gets "address in use".
- Stopping an app server now ends the sync runtime's background work — inbound sessions, live-session readers and embedding passes — and waits for it (`SyncRuntime::stop_background`), so a server restarted in the same process opens its replica stores at once instead of hitting "Database already open" until the last straggler finished.

## [0.18.0] - 2026-10-13

### Added

- `workspace select --sync`, as `workspace init --sync`: bring an existing workspace in and start syncing it in one step. `workspace sync enable | disable | status` switches the server's workspace's sync after the fact (`disable` keeps its sync id) and shows its state. `sapphire-framework-server` exports `WorkspaceSyncCommand`.
- `sapphire-framework-frontmatter` (facade feature `frontmatter`, #237): YAML front matter for Markdown files, to replace the deprecated `serde_yaml` parsers apps carry. `split` (LF or CRLF, body verbatim), `parse` / `parse_optional` / `from_yaml` into a type of your own, `render` / `to_yaml`, and `set_top_level_key`, which changes one key and keeps comments, key order and line endings. YAML is read and written with `serde-saphyr`; untyped values are `Value` / `Mapping` (`serde_json`'s, with `preserve_order`, so hand-written key order survives a round trip). Front matter written by `serde_yaml` reads unchanged; written back, date-like strings come out quoted.

### Changed

- `rmcp` 3.5 (from 1.8). `sapphire-framework-mcp` re-exports it, so an application with its own MCP handler moves to rmcp 3 as well: `rmcp::model::Content` is now `ContentBlock`, `ServerInfo` is `ServerConfig` (`mcp::server_info` returns it), and `ServerHandler::call_tool` returns a `CallToolResponse` (`CallToolResult` converts with `.into()`).

## [0.17.0] - 2026-10-13

### Added

- MCP as a framework feature (facade feature `mcp`, not in `native`). The new `sapphire-framework-mcp` crate holds the tools every app shares — `status`, `workspace_show`, `workspace_search`, `workspace_read_file`, `workspace_list_dir`, `workgroup_show`, `device_list` (read-only), and `workspace_write_tools()` (`workspace_write_file` / `append_file` / `delete_file`) for an app that wants them — written against the server's IPC methods, so one implementation serves both transports: the `mcp` subcommand (`FrameworkCommand::Mcp`, stdio, dialling the running server like the CLI and never starting one) and `/mcp` on the app server's HTTP listener, behind an external device's token. An app adds its own tools with an `rmcp` handler holding a `ToolContext` and hands it over with `AppServer::mcp(McpService::new(..))`; without one it serves the framework's tools alone.
- `sapphire-framework-server`: `<config dir>/server.toml` (`ServerConfig`) — `[http] listen` / `allowed_hosts` and `[mcp] http`, all off or empty by default. Feature `http` adds the HTTP listener (`AppServer::http_listen`, `AppServer::http` for an app's own routes, all behind `sapphire-framework-keys::protect`); feature `mcp` adds `/mcp` there when `[mcp] http = true`.
- `sapphire-framework-ipc`: `Client::is_closed`. `sapphire-framework-workspace`: `AppContext::try_config_dir`.

### Fixed

- The console log goes to stderr, not stdout (#232), in apps (`AppContext::init`) and in the bridge. A subcommand whose stdout is a protocol stream (stdio MCP) or a value for a script (`external-device add`'s token) no longer gets log lines mixed in. journald collects stderr as well, so a service's log is unchanged there.

## [0.15.0] - 2026-10-11

### Added

- External devices (#199): clients that reach the workgroup's applications with a key instead of syncing — a recording pendant, a remote ACP client, a webhook. They live in a synced ledger beside the devices, `<workgroup root>/external_devices/<grain-id>.toml`, each listing the applications it may use (one external device may use several; none by default). The token (`sapphire-ed-…`) is shown once by `add` and `rotate`; the ledger keeps only its SHA-256. `retire` keeps the record, `restore` brings it back, `rotate` keeps the id. Managed with `sapphire-bridge external-device …`, every app's `external-device …` (whose `add` allows that app), and the sync panel's External devices screen. `sapphire-framework-bridge-api` 2.3.0 adds the `external_device.*` methods; `sapphire-framework-registry` adds `ExternalDevices`.

- Primary and secondary devices, elected per workspace from bridge `Hello` messages (`sapphire/hello/1`), with a manual priority: `sapphire-bridge device priority`. `sapphire-framework-bridge-api` 2.1.0 adds `bridge.device_priority_set`, `PeersResult.roles` and `PeerInfo.priority`.
- `sapphire-framework-workspace`: a shared `logging` module — the app log, lifted from the bridge's own `logging` onto the foundation every app server builds on. `AppContext::init` now installs the process's `tracing` subscriber (console on stdout, so journald keeps seeing a service-managed server's output), and `AppServer::run` routes the file layer at `<data dir>/logs/app.log`: the framework's and the app's own targets at info, appending across restarts, rotating at 10 MiB with three rotated files kept. An app server that logged nothing before — no subscriber, so `tracing` silently dropped every event — now logs by building its context, with no wiring of its own. `tail`/`follow` read the file back in the manner of `tail -f`.
- `bridge.workgroup_create` and `bridge.device_retire` on the bridge control plane; the framework and bridge CLIs use them when the bridge runs.
- One workspace per app server (#215). The server keeps the workspace it serves, and whether it syncs, in `<config dir>/workspace.toml`, and comes back to both on start; `workspace.select` switches it without a restart (`workspace.init` and `sync.map` switch to what they make), and `workspace.current` reports it. Only the current workspace syncs on this host. Clients never name a workspace: the `workspace.*` and `sync.*` methods drop `ws` (backend `API_VERSION` 4), `IpcBackend::connect` / `from_client` drop the root, and `IpcBackend::check_cwd` refuses a command run from inside another workspace. The CLI's `workspace` verbs are `init`, `select`, `show` and `map`; the sync panel's Workspace screen shows the current workspace and switches it (open a folder, create one, bring one from the workgroup). A host list (`workspaces.toml`) from a development build migrates once: its first synced workspace (else its first reachable one) becomes the current workspace.
- `sapphire-framework-gui`: `client::FrameworkClient`, `views::*` and `SyncPanel` for workgroup, device and workspace management; every refresh is time-boxed to 5 s and every command to 30 s (join 90 s, service install 5 min), configurable via `ClientConfig::{fetch_timeout, command_timeout, install_timeout}`; `fonts::{system_cjk_font, add_system_cjk_fallback, install_system_cjk_fallback}` (a CJK system font on Windows / macOS / Linux, no bundled assets); `pub use egui`.
- `sapphire-framework-bridge-embed`: the bridge's embedding component — a local Qwen3-VL-Embedding-2B at 1024 dimensions (default, via fastembed/candle) or an OpenAI-compatible endpoint behind one worker. The facade re-exports it as `bridge_embed` under the non-default `bridge-embed` feature (not in `native`: fastembed and candle are heavy); the component is a framework crate because mobile apps embed the bridge in-process.
- `sapphire-framework-bridge-api` 2.2.0: the additive `embed.info` and `embed.embed` control-plane methods, and their client calls.
- Embedding settings (#186): the workgroup configures one local and one remote model (`<workgroup root>/embedding.toml`, synced); each device switches each on or off (`<bridge dir>/embedding.toml`; unset means auto — the local model is off on a CPU without AVX2, the remote one is on) and keeps the remote model's API key to itself (`<bridge dir>/embedding.key`, owner-only, never printed). The remote model is used when it is on, the local one otherwise. Set them with `embedding show | local set|clear|device | remote set|clear|device | key set|clear` on `sapphire-bridge` (which writes the files when no bridge runs) and on every app's CLI, or on the sync panel's new Embedding screen. A running bridge applies a change at once, including one synced from another device, and app servers follow on their next sync.
- Synced vectors (#187): each file's embedding is a file in the workspace, `<root>/.<app>/embedded/<profile>/<sha256>.vec` (a JSON header line, then f16 values), keyed by the file's content hash and a profile naming the model and its settings. It is computed once — by the device that wrote the file's winning version, or by the primary device for everything else — and every other device reads it instead of embedding. The sync filter never makes conflict copies under `.<app>/embedded/`. The primary device removes vectors no live file needs after a day; vectors of a model no longer in use stay. The app server runs these passes in the background after its scans and sessions. `RetrieveStore::embed_pending` takes a `VectorSource`; `WorkspaceState` gains `embed_pending_with`, `remove_stale_vectors` and `refresh_embedder_at`; `EmbedModelInfo` gains `revision` and `max_tokens`.
- Primary backfill (#188): the primary device fills in vectors for other devices' files once their version is ten minutes old (their author has embedded them by then, or will not), on its own every ten minutes as well as after scans and sessions. Server passes send four texts per request, so a search query is never stuck behind a long backfill on the bridge's one worker. `sync.status` reports `embedding` progress (vectors, pending, running), shown by `workspace show` and the sync panel. A model change re-embeds through the same path. `VectorSource::batch_size`; `WorkspaceState::embed_pending_with` takes a batch size; `SyncRuntime::set_backfill_timing`.
- Availability (#190): each bridge records, once a minute, how long it has been running (`<bridge dir>/availability.toml`, per UTC day for the last seven days; sleep is not counted) and announces the share as a tier in Hello — 3 at 99 % or more, 2 at 95 %, 1 at 80 %, 0 below, one lower with under a week of history, none with under an hour. Among candidates of equal priority, the higher tier is elected primary or secondary. The tier is never written to the ledger. `device list` (as `a<tier>`, beside `p<priority>`) and the sync panel's device rows show it.
- `sapphire-framework-bridge-api` 2.3.0: `embed.settings`, `embed.model_set`, `embed.device_set`, `embed.key_set` and `embed.key_clear` with their client calls and types; `EmbedInfoResult.note` says why embedding is off; feature `cli` holds the shared `embedding` subcommands.

### Changed

- The public APIs are crates of their own, versioned by the API and not by the framework (#218): `sapphire-framework-server-api` 4.0.0 holds the app server's common methods and types (moved out of `sapphire-framework-backend`, which re-exports it as `protocol`; `API_VERSION` is its major), and `sapphire-framework-bridge-api` now holds only the bridge's wire types — its `BridgeClient` and `handshake_data` moved to the new `sapphire-framework-bridge-client`. Neither API crate depends on `sapphire-framework-ipc`; each has its own `ManagedBy`. `SearchMode`, `FileSearchResult` and `BackendEvent` on the wire are the API crate's; `LocalBackend` converts from the workspace's.
- The handshake also carries the application's own API version (`ClientInfo.app_api` / `ServerInfo.app_api`, absent when unused): `AppServer::app_api(n)` reports it, and a client that names one refuses a server that speaks another or none (`ipc::Error::AppApiVersionMismatch`). `IpcBackend::connect` takes the `app_api` it expects.

- `sapphire-framework-keys` authenticates against the workgroup's external devices: `protect(AuthConfig, router)` with a `Verifier`, normally `BridgeVerifier::new(app, version)`, which asks the bridge (`external_device.authenticate`) and caches a success for 30 seconds; a refused token is 401, a bridge that cannot be asked is 503. `Authenticated` now carries the external device's `id` and `name`. `KeyStore`, `KeyEntry` and the per-server `keys.toml` of raw tokens are removed: re-create existing keys as external devices.

- A workspace syncs as a star as soon as a primary device is elected, around its primary and secondary devices. One candidate (a device at priority >= 1, the default) is enough: the devices at priority 0 then sync only through it. Set every device's priority to 0 to keep the full mesh.
- Until availability (#190) exists, ties between equal priorities fall to the device id, which is arbitrary. Raise the priority of your always-on machine so that it is the one elected.
- Raising a priority does not move a role that is already held: the election is non-preemptive, so the new priority counts only when the role is next free.
- `workspace show` shows the server's workspace, then the workgroup's workspaces of the app.
- `StatusReport` / `StatusRow` live in `backend::protocol` (still re-exported from the server crate).
- `sapphire-framework-bridge-api` is versioned on its own (2.0.0; its major is the control-plane `API_VERSION`), no longer `version.workspace`.

### Breaking
- `WorkspaceState::sync` is `sync_full` (#478). The full re-index method is renamed so it is not confusable with `sync_retrieve` (the mtime/size incremental refresh). Callers must update; no deprecated shim is provided.

- Backend `API_VERSION` 3 (search results carry a `snippet` instead of chunks) and bridge-api 2.0.0 (`API_VERSION` 2): replace and restart every CLI, server and bridge on a host together; a CLI and a server must be the same build.
- Backend `API_VERSION` 4 (#215): no `ws` parameter; `workspace.select` and `workspace.current` replace `workspace.list` and `workspace.forget`. `WorkspaceHost` holds one workspace (`DEFAULT_MAX_OPEN`, `DEFAULT_IDLE` and `AppServer::limits` are gone); `HostRegistry` is gone; `sync_router` and `workspace_router` take a `Current`. Upgrade note: a server comes up with no workspace until one is selected — run `<app> workspace select <dir>` (or `init`) once, or pick it in the GUI.
- The chunker was removed from `sapphire-framework-retrieve`: a file is one document with one vector, and longer input is truncated.
- `FileSearchResult.chunks` and `ChunkHit` are replaced by `FileSearchResult.snippet`; `Document.chunks` and the `Chunker` types are gone. Downstream: sapphire-timer's `search` command and sapphire-journal's MCP search output must switch to `snippet`, and sapphire-journal-core no longer compiles until it drops `chunks: None` from the `Document` it builds (`crates/sapphire-journal-core/src/cache.rs`).
- The retrieve cache rebuilds itself once on first open (the retrieve store's own `schema_version`, now 2; unrelated to the workspace crate's `RETRIEVE_SCHEMA_VERSION`): the old store is wiped, and the first sync after it — incremental or full — re-indexes the whole workspace. `WorkspaceState` clears the track store whenever it finds an empty retrieve store next to recorded file stamps, which also covers the redb `UpgradeRequired` reset.
- `sapphire-framework-session`: `run_session` now takes `&tokio::sync::Mutex<Replica>` instead of `&mut Replica`. It locks the replica itself, only from after the peer's `Hello` is in through to the end of the exchange — not while waiting for it — so a caller that used to pre-lock a `Mutex<Replica>` around the whole call should pass the mutex itself instead: pre-locking defeats the fix, pinning the replica against a concurrent scan or another session for as long as a slow-to-speak peer is waited on (issue #163).
- Embedding moved to the bridge: one model per host, and apps ask it over IPC (`embed.info` / `embed.embed`) instead of each building and linking their own embedder. No embedding is a normal state — a missing or disabled configuration, a stopped bridge, or a model that failed to load all mean search falls back to FTS only, not an error.
- `RetrieveConfig.embedding`, `EmbeddingConfig` and `build_embedder` were removed, and so was the `fastembed-embed` feature (`sapphire-framework-retrieve` keeps only the `Embedder` trait; `RetrieveConfig` keeps `db` and `hybrid`). Configure embedding on the bridge (see the embedding settings entry above). `WorkspaceState::load_embedder()` now takes no config argument: it asks the bridge and configures the vector store with the reported model and dimension (`configure_vectors`); apps pass only the vector DB kind via `WorkspaceState::set_vector_db(RetrieveConfig.db)`. `WorkspaceState::embedder()` returns an `Arc` (the embedder can be replaced while a caller holds it), and `sync_and_embed` asks the bridge again every time (`refresh_embedder`), following it to another model or to none.
- sapphire-journal follow-up needed: it configures `[cache.retrieve.embedding]` and calls `build_embedder` with the `fastembed-embed` feature, all of which is gone — a follow-up issue in that repository tracks the migration.

### Fixed

- A device that is neither primary nor secondary no longer loses every sync session during a primary handover (#192). It keeps the sessions the star would close until it holds one with a primary or secondary device of its own view, so a stale view for one Hello round cannot leave it without a path.
- `sapphire-framework-bridge`: a join whose device name differs from the one the invite was issued for is refused before the invite is spent (`Invites::redeem_as`), so the joiner can retry with the right name instead of needing a new ticket.
- `sapphire-framework-bridge`: an inbound stream for the workgroup's own workspace no longer blocks the accept loop — and with it every other peer's stream, for any other workspace — until its replication session finishes or times out. The session now runs on its own task; the replica's own lock still serialises these sessions one at a time, so nothing runs more concurrently than before, but the accept loop itself is free to move on (#164).
- `sapphire-framework-sync`: a scan's "known content → settle, don't record" short-circuit (added for #157) matched a local write against *any* sibling version at the path, not just the current winner. A write that changed which content was at a path, but happened to land on bytes already present as a *losing* conflict sibling, was discarded instead of recorded — destroying the previous winner's only copy (the file) with nothing recording that it was superseded, and no conflict copy to fall back on (conflict copies exist for losers, never for the winner). Now matched against the winner specifically, which is also what the branch's own premise (disk already holds the version the store knows, only the bookkeeping is stale) actually describes (#161).
- `sapphire-framework-bridge`: the data plane's relay now ends as soon as either direction ends, instead of waiting for both. A peer stream the far bridge has no route for — the state two hosts pass through whenever one enables a workspace before the other — left the relay open on the near side for ever, because the app-server-to-peer direction only ends when the app server closes and the app server was the one waiting for a `Hello`. The dialling app server therefore waited on a peer that was already gone, holding its replica's lock while it did: on a transport with no half-close to fall back on (Windows named pipes) for ever, and elsewhere as a bare `expected Hello, got None`. The inbound loop also logs the inbound streams it hangs up on, which is what explains the retry traffic that follows (#159).
- `sapphire-framework-session`: the initial exchange now gives up on a peer that never sends `Hello`, after `HELLO_TIMEOUT`, rather than waiting on it for ever while holding the replica's lock (#159).
- `sapphire-track`: change detection no longer misses edits made within the same second as the last scan. Stored mtimes are now nanosecond-resolution and the stored file size is compared too; the track snapshot value format changed accordingly, so `Workspace::track_db_path()` moved to `track_v2.redb` and pre-existing `track_v1.redb` snapshots are orphaned (one full re-index rebuilds them). Consumers of `TrackStore::mtimes()`/`Observed` must adapt to the new `(mtime_ns, len)` value (#118).
- `sapphire-framework-ipc`: the Windows named-pipe name now includes a hash of the endpoint directory, so same-name endpoints in different directories no longer collide. The pipe-name shape changed, so on Windows an old client and a new server will not find each other (#151).

## [0.12.0](https://github.com/fluo10/sapphire-workspace/compare/v0.11.0...v0.12.0) - 2026-05-23

### Changed

- `sapphire-sync`: bump `git2` from 0.20 to 0.21. This pulls in a new major of `libgit2-sys` (a `-sys` crate with a `links` key), released as a minor bump to avoid silent build failures for downstream crates that depend on a different `libgit2-sys` major. See `RELEASING.md` for the `-sys` policy.

### Internal

- Adopt release-plz for automated version bumps, CHANGELOG generation, and crates.io publishing.
- Add `.DS_Store` to `.gitignore`.

## [0.11.0] - 2026-05-16

### Changed (breaking)

- `sapphire-retrieve`: `JsonChunker` is renamed to `JsonlChunker` and reduced to per-line JSON parsing with a raw-text fallback for partial writes. The previous array / nested-messages support was unused outside the JSONL path. (#53)
- `sapphire-workspace`: plain `.json` files are no longer indexed. The bulk indexer and `on_file_updated` now skip them; only `.jsonl` is processed through the JSONL chunker. (#53)
- `sapphire-workspace`: existing retrieve indexes built on a previous version will have stale chunk boundaries for `.jsonl` files. A re-index is recommended after upgrading so that subsequent appends are picked up incrementally rather than re-embedding the file.

### Performance

- `sapphire-workspace`: `on_file_updated` pre-chunks `.jsonl` files line-by-line instead of falling back to the storage-layer paragraph chunker. Previously every append shifted chunk boundaries and re-embedded most of the file; now existing lines retain their `(doc_id, line_start)` identity and only the appended lines are embedded. (#53)

### Changed

- `sapphire-retrieve`: bump `lancedb` from 0.27 to 0.29 and `arrow-array` / `arrow-schema` from 57 to 58 in lockstep. (#55)
- `sapphire-workspace`: bump `md-5` from 0.10 to 0.11. (#52)

## [0.10.1] - 2026-04-22

### Fixed

- `sapphire-workspace`: `WorkspaceState::write_file` could not create new files — `canonicalize_or_parent` returned paths with a trailing separator (e.g. `/workspace/memory/daily/2026-04-19.md/`) for not-yet-existing files, and `std::fs::write` failed with `EISDIR`. `Path::join` with an empty path appends a separator; the walk-up loop now seeds its suffix with `PathBuf::from(name)` on the first iteration. Existing files were unaffected because the `canonicalize()` fast-path skipped the buggy branch. (#48)

## [0.10.0] - 2026-04-20

### Changed (breaking)

- `sapphire-sync`: `SyncConfig` collapsed back into a single flat struct (`backend`, `remote`, `branch`); `WorkspaceSyncConfig` and `UserSyncConfig` are gone. The workspace/user split no longer carries meaningful distinction once `device_id` moves out of config. (#45)
- `sapphire-sync`: `sync_interval_minutes` dropped from `SyncConfig`; periodic cadence is the host app's concern (the CLI exposes it as `UserConfig::sync_interval_minutes`).
- `sapphire-retrieve`: `RetrieveConfig::sync_interval_minutes` and `sync_interval()` removed.
- `sapphire-workspace`: `WorkspaceState::sync_git` / `sync_retrieve` / `periodic_sync` helpers removed. `watch` in the CLI collapses its two independent timers into a single `periodic_sync()` tick backed by `sync()`.
- `sapphire-workspace`: `WorkspaceState::open_configured` no longer takes a device id / defaults pair — it reads them from the workspace's `AppContext`.
- `sapphire-workspace`: `device_id` is no longer stored in `config.toml`. `AppContext::device_id()` is now a get-or-create accessor backed by `<data_dir>/device_id`; first call generates a UUIDv7 and persists it.
- `sapphire-workspace`: `AppContext` gains `data_dir` / `set_data_dir`, and the library's `dirs` dependency is dropped. Host apps are expected to resolve and inject both `cache_dir` and `data_dir` at startup so the library stays portable to mobile sandboxes.
- `sapphire-sync`: git auto-sync commits now use an RFC 822 / `git interpret-trailers` compatible `Device-Id:` trailer (message becomes `auto: sync by [<uuid>]\n\nDevice-Id: <uuid>`). `GitSync` exposes only `with_device_id(Uuid)`; commit formatting is fully encapsulated.

### Added

- `sapphire-sync`: `DeviceRegistry` backed by a JSONL file (`{marker}/devices.jsonl`) recording each device's hostname, app id/version, platform, arch, and `registered_at` / `updated_at` timestamps. Enables reverse lookup from commit UUIDs and a stable 1-based Device Number derived from UUIDv7 order. (#46)
- `sapphire-workspace`: `DeviceContext` (process-wide device state) on `AppContext` via `set_device_defaults`, `device()`, and `update_device_name_if_newer`. Host-detected fields (hostname, app_id, app_version, platform, arch) are always refreshed from the running binary on open; only user-editable fields (`name`, `updated_at`) follow the "newer `updated_at` wins" rule, so an app-version bump no longer touches `updated_at`.
- `sapphire-workspace-cli`: `device {list, set-name, show}` subcommands exposing the registry; renames are staged via the git backend so the next `sync` propagates them.
- `sapphire-workspace-cli`: top-level `tracing_subscriber` initialised once in `main()`; device-id persistence failures now surface via `tracing::error!` instead of ad-hoc `eprintln!`.

### Renamed

- `sapphire-sync`: `client` / `client_version` renamed to `app_id` / `app_version` across the device registry — this is a local-first app, not client-server, and the new names match `env!("CARGO_PKG_NAME")` / `env!("CARGO_PKG_VERSION")`.

## [0.9.0] - 2026-04-18

### Changed (breaking)

- `sapphire-retrieve`: full-text search now indexes **chunks** (via `chunks_fts`) instead of whole documents. `search_fts`, `search_similar`, and `search_hybrid` all return `Vec<FileSearchResult>` — each file carries a `chunks` array with the matched line ranges (`line_start`, `line_end`), so MCP / AI callers can see *where* inside a file a match occurred without re-reading the whole document.
- `sapphire-retrieve`: `SearchResult` / `ChunkSearchResult` / `dedup_chunk_results` / `merge_rrf` removed; replaced by `FileSearchResult` / `ChunkHit` / `merge_rrf_files`.
- `sapphire-retrieve`: Query structs introduced (`FtsQuery`, `VectorQuery`, `HybridQuery`) with builder methods. All three take `query: &str` as a common field; `VectorQuery` / `HybridQuery` also accept an `Embedder` (mandatory for vector, optional for hybrid — `None` falls back to FTS-only). Callers no longer pre-compute embeddings.
- `sapphire-retrieve`: `RetrieveStore::search_hybrid` added to the trait with a default implementation, and exposed on `RetrieveDb`.
- `sapphire-retrieve`: `search_fts` / `search_similar` / `search_hybrid` accept an optional `path_prefix` that is pushed down to the backend (SQLite `GLOB`, LanceDB `only_if`), replacing the post-filter that previously lived in `WorkspaceState`.
- `sapphire-retrieve`: chunk schema changed from `(line, column)` to `(line_start, line_end)` — inclusive line range. `TextChunk`, `Chunk`, and all backend schemas updated.
- `sapphire-retrieve`: `documents.body` column / field dropped from storage (still used as chunker input when `Document::chunks` is `None`). SQLite `documents_fts` virtual table removed; LanceDB FTS now indexes `chunks_meta.text`.
- `sapphire-retrieve`: **schema migration required.** SQLite databases on version `<4` are automatically wiped and recreated on first open (next sync re-indexes the workspace). LanceDB is bumped to `lancedb_v4/`; the old `lancedb_v3/` directory is no longer used and can be removed manually.
- `sapphire-retrieve`: `title` field removed from `Document` and `FileSearchResult`; `doc_title` dropped from `Chunk` and all backend schemas. Embedding text no longer prepends the title. Display names should be resolved by the application layer from `path`. (#43)

### Added

- `sapphire-workspace`: file operation methods (`read_file`, `read_file_range`, `write_file`, `append_file`, `delete_file`) now validate that paths resolve within the workspace root, preventing path traversal attacks. A new `allow_external_paths` flag on `AppContext` lets applications opt in to external file access — external files use plain `std::fs` without index or sync updates. (#42)

## [0.8.1] - 2026-04-13

### Fixed

- `sapphire-sync`: SSH credentials callback no longer loops infinitely when `ssh-agent` returns a credential that fails authentication. The callback now tracks attempt index and cycles through methods (ssh-agent → key files) instead of retrying the same method. (#38)
- `sapphire-sync`: remote push rejections are now logged via `tracing::warn` (previously silently ignored due to missing `push_update_reference` callback).

### Added

- `sapphire-sync`: `tracing` instrumentation in `sync_git` for observability (fetch/merge/push cycle start, early-return, push result).

## [0.8.0] - 2026-04-12

### Changed

- `sapphire-sync`: `SyncConfig` split into three types — `WorkspaceSyncConfig` (workspace-level: `backend`, `remote`, `branch`, `sync_interval_minutes`), `UserSyncConfig` (device-level: `device_id`), and `SyncConfig` (flattened combination; TOML `[sync]` section layout unchanged).
- `sapphire-retrieve`: `RetrieveConfig` gains `sync_interval_minutes: Option<u32>` and a `sync_interval()` helper, enabling independent scheduling of the retrieve cache refresh from git sync.
- `sapphire-workspace`: `WorkspaceState::open_configured` now takes `&SyncConfig` instead of `&WorkspaceConfig`.  `load_retrieve_backend`, `load_embedder`, `sync_and_embed`, and `embed_pending` now take `&RetrieveConfig` directly.
- `sapphire-workspace`: added `sync_git(&SyncConfig)` and `sync_retrieve(&RetrieveConfig)` as independent public methods; `periodic_sync()` is now a convenience wrapper over the two.
- `sapphire-workspace`: `src/config.rs` is now re-exports only (`sapphire_retrieve::config` and `sapphire_sync::config`); all config struct definitions live in their home crates.
- `sapphire-workspace-cli`: `UserConfig` (with `load`, `save`, and env-var overrides) moved into the CLI crate.  Layered config loading (`load_layered`) removed — a single user config file is used.
- `sapphire-workspace-cli`: `watch` command now runs two independent timers: one for git sync (`config.sync.sync_interval()`) and one for retrieve cache refresh (`config.retrieve.sync_interval()`).

### Removed

- `WorkspaceConfig` and `UserConfig` removed from the public API of `sapphire-workspace`.
- `.sapphire-workspace/config.toml` is no longer read for sync or retrieve settings (the marker directory is still used for workspace root discovery).

## [0.7.1] - 2026-04-12

### Fixed

- `sapphire-sync`: SSH push and fetch now authenticate correctly via libgit2.  Previously `remote.push()` / `remote.fetch()` were called without `RemoteCallbacks`, causing push to silently fail against SSH remotes.  Authentication is now attempted in order: ssh-agent → `~/.ssh/id_ed25519` → `~/.ssh/id_ecdsa` → `~/.ssh/id_rsa`. (#30)

## [0.7.0] - 2026-04-11

### Changed

- `WorkspaceState::retrieve_db()` now returns `Arc<dyn RetrieveStore>` instead of the concrete `RetrieveDb` type.  Callers that previously called methods on `RetrieveDb` directly should switch to the `RetrieveStore` trait interface.
- `sapphire-retrieve`: added backend factory functions `open_sqlite_fts`, `open_sqlite_vec`, `open_lancedb`, `open_in_memory` — each returns `Arc<dyn RetrieveStore + Send + Sync>` (feature-gated as before).
- `sapphire-retrieve`: `RetrieveDb::dedup_chunk_results` moved to a crate-level free function `dedup_chunk_results`; the method on `RetrieveDb` is kept as a deprecated shim.
- `sapphire-retrieve`: `wipe_db_files` is now `pub` (was `pub(crate)`).
- `sqlite-store` feature is now enabled by default (previously opt-in); the default feature set now includes `sqlite-store`, `lancedb-store`, `fastembed-embed`, and `git-sync`.

### Deprecated

- `RetrieveDb` — use `Arc<dyn RetrieveStore>` returned by `WorkspaceState::retrieve_db()` instead.  `RetrieveDb` re-export is kept for one release to ease migration.

## [0.6.0] - 2026-04-11

### Added

- `WorkspaceState::retrieve_files` — unified search method supporting full-text, semantic, and hybrid (FTS + semantic via Reciprocal Rank Fusion) modes with configurable weights; accepts an optional folder path filter for scoping results.
- `WorkspaceState::sync_workspace_incremental` — mtime-based incremental indexer that only re-indexes files changed since the last sync, making periodic background refreshes much cheaper than a full rescan.
- `WorkspaceState::periodic_sync` — orchestrates a full sync cycle: git sync (if configured) followed by an incremental cache refresh.
- `SyncConfig::device_id: Option<Uuid>` and `SyncConfig::ensure_device_id()` — per-device UUID embedded in git commit messages for tracing sync origin across devices.
- CLI: layered config loading via the `config` crate — workspace-level `{marker}/config.toml` (shared across devices) merged with a per-user override file (`$XDG_CONFIG_HOME/sapphire-workspace/config.toml`).
- CLI: per-device UUID managed in the user-level config; git commits carry the message `auto: sync [<uuid>]`.

### Changed

- `sync_interval_minutes` moved from `SyncConfig` (`sapphire-sync`) to `WorkspaceConfig` (`sapphire-workspace`); periodic sync is now orchestrated by `WorkspaceState` to cover both git sync and cache refresh.

### Removed

- `sapphire_workspace::util::merge_toml_values` — use the `config` crate directly for layered config merging.

## [0.5.1] - 2026-04-08

Internal repository restructure; no public API changes.

## [0.5.0] - 2026-04-08

### Added

- `AppContext` struct — cross-platform cache directory helper; carries `app_name` and computes `cache_dir()` / `model_cache_dir()` on all platforms (XDG on Linux, Platform-specific on macOS/Windows).
- `Workspace::from_root_with_uuid` / `Workspace::find_from_with_uuid` — open or discover a workspace when the UUID is already known (avoids recomputing from the path).
- `Workspace.uuid` stored as a field on construction (previously recomputed on every call to `uuid()`).
- `SyncConfig.sync_interval_minutes: Option<u32>` (in `sapphire-sync`) — configures automatic periodic sync; `sync_interval()` helper returns the value as `std::time::Duration`.

### Changed

- `Workspace::open_with_ctx` / `Workspace::find_with_ctx` and related methods now accept an `AppContext` as the first argument (was a separate `app_name: &'static str` parameter).
- `WorkspaceState` construction methods require an explicit `AppContext`; there is no longer a default (implicit) context.
- `Workspace.ctx` is now a public field so downstream crates can read `app_name` and `cache_dir` directly.
- `SyncConfig` and `SyncBackendKind` moved to `sapphire_sync::config` (public module); `sapphire-workspace` re-exports them via `pub use`.
- `RetrieveConfig`, `VectorDb`, and `EmbeddingConfig` moved to `sapphire_retrieve::config` (public module); `sapphire-workspace` re-exports them via `pub use`.
- `VectorDb` is now a top-level field of `RetrieveConfig` (`retrieve.db` in TOML) instead of nested inside `EmbeddingConfig`.
- `AppContext.cache_dir()` renamed from `cache_base()`; `app_name` is now folded into the cache path automatically.
- `EmbedderConfig.cache_dir: Option<PathBuf>` added to `sapphire-retrieve`; callers inject the model cache directory via `AppContext.model_cache_dir()` instead of relying on `dirs`.

### Removed

- `AppContext::set_model_cache_dir()` — replaced by `set_cache_dir()` which covers the same use-case.
- Implicit default `AppContext` on `WorkspaceState`; callers must supply one explicitly.

## [0.4.0] - 2026-04-06

### Added

- `WorkspaceState::read_file(relative)` — read a workspace-relative text file and return its contents as a `String`.
- `WorkspaceState::read_file_range(relative, start_line, end_line)` — read a line range from a workspace-relative text file (1-indexed, inclusive; `end_line: None` reads to EOF; out-of-bounds lines are silently clamped).
- `WorkspaceState::list_dir(relative)` — list the direct children of a workspace-relative directory, returning `(workspace-relative path, is_dir)` pairs sorted alphabetically.

## [0.3.0] - 2026-04-06

### Added

- `Workspace::find_with_app_name` / `Workspace::find_from_with_app_name` — discover a workspace using a custom app name so that host applications (e.g. `sapphire-journal`) can keep their marker directories and XDG caches in their own namespace.
- `Workspace::from_root_with_app_name` — open a workspace at a known path with a custom app name.
- `path_uuid` free function — compute the stable UUIDv8 workspace identifier without constructing a `Workspace`.  Useful for host crates that share the same cache namespace.

### Changed

- Workspace UUID algorithm switched from UUIDv3 (SHA-1 + external namespace) to **UUIDv8** derived from the MD5 hash of the canonicalised path.  The UUID is now self-contained and does not depend on any compile-time namespace constant.  Existing cached data (SQLite DB, LanceDB directory) must be regenerated after upgrading.
- `Workspace::app_name` is now a `&'static str` instead of a `String`; construction via the `_with_app_name` variants requires a `'static` string literal.
- `Workspace::cache_dir()` now incorporates `app_name` in the XDG path: `$XDG_CACHE_HOME/{app_name}/{uuid}/`.
- Bumped `sapphire-retrieve` and `sapphire-sync` dependencies to `0.3.0`.

### Removed

- Internal `marker` field on `Workspace` replaced by `app_name`; marker directory name is always computed as `".{app_name}"` on the fly.

## [0.2.0] - 2026-04-06

### Added

- Initial public release of `sapphire-workspace`.
- `Workspace` struct with marker-based discovery (`find`, `find_from`, `from_root`).
- `WorkspaceState` — lazily initialises the retrieve DB, embedder, and sync backend.
- `WorkspaceConfig` stored in `{marker}/config.toml` (TOML).
- `UserConfig` legacy fallback loaded from `$XDG_CONFIG_HOME/sapphire-workspace-cli/config.toml`.
- Sync backend selection: `auto` (default), `git`, `none`.
- File-level index helpers: `write_file`, `append_file`, `delete_file`, `on_file_updated`, `on_file_deleted`.
- Bulk indexer (`sync_workspace`) supporting Markdown, plain text, JSON, and JSONL files.
- JSON/JSONL chunking via `sapphire-retrieve`'s `JsonChunker`; source line positions preserved in `ChunkSearchResult`.
- `fastembed-embed`, `lancedb-store`, `sqlite-store`, `git-sync` feature flags.
- Re-exports of `sapphire-retrieve` and `sapphire-sync` public APIs.

[0.11.0]: https://github.com/fluo10/sapphire-workspace/compare/v0.10.1...v0.11.0
[0.10.1]: https://github.com/fluo10/sapphire-workspace/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/fluo10/sapphire-workspace/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.8.1...workspace-v0.9.0
[0.8.1]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.8.0...workspace-v0.8.1
[0.8.0]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.7.1...workspace-v0.8.0
[0.7.1]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.7.0...workspace-v0.7.1
[0.7.0]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.6.0...workspace-v0.7.0
[0.6.0]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.5.1...workspace-v0.6.0
[0.5.1]: https://github.com/fluo10/sapphire-workspace/compare/workspace-v0.5.0...workspace-v0.5.1
[0.5.0]: https://github.com/fluo10/sapphire-journal/compare/workspace-v0.4.0...workspace-v0.5.0
[0.4.0]: https://github.com/fluo10/sapphire-journal/compare/workspace-v0.3.0...workspace-v0.4.0
[0.3.0]: https://github.com/fluo10/sapphire-journal/compare/workspace-v0.2.0...workspace-v0.3.0
[0.2.0]: https://github.com/fluo10/sapphire-journal/releases/tag/workspace-v0.2.0
