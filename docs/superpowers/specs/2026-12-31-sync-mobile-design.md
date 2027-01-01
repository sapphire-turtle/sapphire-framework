# sapphire-sync on a phone — design

Status: approved in conversation 2026-12-31. Builds on `2026-10-16-mobile-android-design.md`
as revised by `2026-11-26-remove-bridge-design.md`. Replaces the closed work on
`feat/sync-mobile-android`, which predates the bridge's removal; nothing is merged from it.

## Why

The same folder a person keeps on their PC, at hand on their phone. It is the first of the
sapphire apps on a phone, so what it needs goes in the framework where the others need it too.

## Goals

- sapphire-sync runs on Android, then on iOS, from one app crate: the screens and the
  server are the desktop's, and only the entry and the project files are per OS.
- **Join**: scan the invite's QR code shown on the PC, or paste its ticket.
- **Screens**: Files and Settings at the bottom. Files is the desktop's explorer: previews,
  moves, renames, trashing, undo.
- **Sync** both ways with a PC while the app is open, resuming when it is opened again.
- A setting that applies on a restart applies on a phone too, without closing the app.
- CI builds the Android app.

## Non-goals

Background sync; files visible to other apps; stores, signing and release files; an
in-app updater on a phone.

## Constraints

- Code under `sync/` uses the framework through the facade alone (CI checks it).
- Workspaces live in the app's private storage, under `<data dir>/workspaces/<name>`.
- Ids: Android `org.sapphire_turtle.sapphire_sync` (Android allows no hyphen), iOS
  `org.sapphire-turtle.sapphire-sync`. The first install fixes them.
- Android: minSdk 26, compile/targetSdk 36, arm64-v8a and x86_64.
- iOS cannot be built on the developer's machine: a macOS CI job builds it and starts it on
  a simulator.

## Approaches

1. **One Rust app, thin per-OS projects (picked).** egui everywhere, the server in the app's
   process. Most is shared, and the framework's phone layer and corundum's demo projects
   for both OSes already work this way.
2. Native UIs (Compose, SwiftUI) over a Rust core. The most native feel, but two more UIs to
   write and a binding layer, for each app.
3. Reviving the old branch. It starts a bridge that no longer exists, and conflicts with the
   desktop's explorer; redoing it on `main` is less work.

Where files live: private storage (picked) over a shared folder, which needs Android's
all-files permission and has no iOS equivalent.

## Design

- **`sync/crates/sapphire-sync-ui`** (`publish = false`): the app — `App`, its screen, its
  strings and icon — moved out of `sync/desktop`. The desktop keeps its command line,
  launcher and package.
- **`sync/mobile`** (`sapphire-sync-mobile`, `publish = false`): the identity, the server and
  `android_main`. `sync/mobile/android/` is the Gradle project; `sync/mobile/ios/` joins it
  in the second PR.
- **`gui::mobile`** runs the server with `serve_restarting`, so `server.restart` works. This
  changes the type an app passes to `run_android`; no released app uses it.
- **Phone wording**: with its server down, a phone shows the failure and no
  "install & start" button, as there is no service to install.
- **Releases**: the phone edition names no release source, so it never looks for or offers
  the desktop's files.

## Delivery

PR 1 is the shared parts and Android. PR 2 is iOS: `gui::mobile::run_ios`, an XcodeGen
project after corundum's demo, a macOS CI job, and the log half of #333 (the limits half is
already in corundum). It gets its own plan once PR 1 is in.

## What is verified where

The emulator: start, join by pasted ticket, sync both ways with a PC build, restart from
Settings, and coming back from the background. **Scanning a QR code needs a real phone**: the
emulator has no camera to point at the code. Japanese typing with a phone's own keyboard is
also only seen on one. The PR says which of these were tried.
