# sapphire-sync on Android Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An Android app of sapphire-sync that joins a workspace, browses it and syncs it, sharing its screens and server with the desktop and with the iOS app to come.

**Architecture:** The desktop's `App` moves to a UI crate both editions use. The framework's phone host runs the app server with `serve_restarting` in the app's process. A thin cdylib and a Gradle project (GameActivity) start it.

**Tech Stack:** Rust 1.99, egui/eframe 0.38, corundum-framework 0.13.3, iroh, cargo-ndk, NDK 28.2.13676358, AGP 8.10.1, Gradle 8.14.3, JDK 17.

**Spec:** `docs/superpowers/specs/2026-12-31-sync-mobile-design.md`

## Global Constraints

- Work on branch `feat/sync-mobile`, in a checkout of its own. Stage by path.
- `sync/` crates take no normal or build dependency on a `sapphire-framework-*` crate but the facade.
- Android id `org.sapphire_turtle.sapphire_sync`; library `sapphire_sync_mobile`; minSdk 26, compile/targetSdk 36; ABIs `arm64-v8a`, `x86_64`.
- New crates are `publish = false`; no version of any crate is bumped.
- Each user-visible string is in both `en` and `ja`.
- User-visible changes get an entry under `## [Unreleased]` in the root `CHANGELOG.md`.
- Android commands need `ANDROID_NDK_HOME` set to `<Android SDK>/ndk/28.2.13676358`; Gradle also `JAVA_HOME` (a JDK 17) and `ANDROID_HOME` (the SDK). The host needs cargo-ndk, SDK platform 36, the Rust targets `aarch64-linux-android` and `x86_64-linux-android`, and for Task 6 the emulator.

## Review Focus

1. **The app comes back after minutes in the background**: sync resumes by itself, without a restart. (Task 6, on the emulator)
2. **The scanner is closed, or reads a QR code that is no invite**: a ticket already typed stays, and the form says the code is not an invite. (Task 2)
3. **The server fails on a phone**: the banner says so and offers no service to install. (Task 3)
4. **The screen is turned, or dark mode changes, in the middle of a join**: the app is not restarted and what was typed stays. (Task 6; the manifest's `configChanges`)
5. **A restart from Settings**: the server comes back over the same in-process endpoint, and the workspace is still selected. (Task 1)

---

### Task 1: The phone's server restarts in place

**Files:**
- Modify: `crates/sapphire-framework-server/src/{lib.rs,command.rs,error.rs}` (Step 1), `crates/sapphire-framework-gui/src/mobile/{mod.rs,android.rs}`
- Test: `crates/sapphire-framework-gui/tests/in_process_restart.rs` (its own binary: the carrier is per process)

**Interfaces:**
- Produces, in `gui::mobile`, replacing `BuildServer`:
  - `pub struct PhoneServer`
  - `PhoneServer::new<A, F>(ctx: &'static AppContext, owner: A, build: F) -> PhoneServer where A: AppSettings + Clone, F: Fn(&Settings) -> AppServer + Send + Sync + 'static` (add the bounds `serve_restarting` needs to be spawned)
  - `pub async fn start_services(server: PhoneServer)`
  - `run_android(android_app, options: MobileOptions, server: PhoneServer, create) -> !`

- [ ] **Step 1: Make `main` compile for the phones again**, as its own commit. On 2026-12-31 `cargo ndk -t x86_64 check -p sapphire-framework --no-default-features --features mobile,explorer,redb-store` fails in `sapphire-framework-server`: `src/lib.rs`, `src/command.rs` and `src/error.rs` use `ServiceSpec`, `Environment`, `ServiceCommand`, `SystemManager` and `Error` of `corundum-framework-service`, which leaves them out on Android and iOS. Leave out what is built on them there too, under the same `cfg(not(any(target_os = "ios", target_os = "android")))`: the `service` command, `AppServer::service_spec()` and `Error::Service`. `app_service_spec(app_name, version)` is **not** gated — it is a pure `ServiceSpec` literal with no dependency on the gated types, and its three desktop callers (`sync/desktop/src/package.rs:33`, and the same line in journal's, ledger's and tally's `desktop/src/package.rs`) keep it on every target. That is the whole of the API change: `AppServer::service_spec()` disappears from a phone build, so it is recorded as breaking in Step 6 alongside `BuildServer`. Desktop builds keep their API in full. Crates after the server were not reached; fix what they report the same way. Expected: the check passes, and `cargo test -p sapphire-framework-server` still does. Task 7's CI job keeps it so.
- [ ] **Step 2: Write the failing test** `a_restart_brings_the_phones_server_back_with_its_workspace`: set the directories as `in_process.rs` does, `start_services(PhoneServer::new(&CTX, (), build))` where `build` adds to an `AtomicUsize` and mounts `lone_runtime`; a `FrameworkClient` sends `WorkspaceInit { sync: true }`, then `Command::Restart`. Assert: the outcome is `Ok`, the count reaches 2, the server is up again, and `current.root` is the same workspace.
- [ ] **Step 3: Run it**: `cargo test -p sapphire-framework-gui --features mobile --test in_process_restart`. Expected: does not compile (`PhoneServer` missing).
- [ ] **Step 4: Implement.** `start_services` sets the in-process carrier, calls `ctx.init(AppKind::Server)`, and spawns `serve_restarting(ctx, owner, |s| build(s).signals(false))`; an error is logged as today. `run_android` still calls `prepare_dirs` before it.
- [ ] **Step 5: Run it and `--test in_process`.** Expected: PASS.
- [ ] **Step 6: Changelog (Breaking: `mobile::BuildServer` is `PhoneServer`) and commit.**

### Task 2: Join by scanning the invite

**Files:**
- Modify: `crates/sapphire-framework-gui/Cargo.toml` (`mobile` adds `corundum-framework-gui/qr-scan`), `crates/sapphire-framework/Cargo.toml` (`mobile` adds `sapphire-framework-gui/qr-scan` — see Interfaces), `src/platform/mod.rs`, `src/views/workspaces.rs`, `locales/{en,ja}/sapphire.ftl`

**Interfaces:**
- Produces: `platform::{qr_scanner_available, scan_qr}` re-exported under `feature = "mobile"`; `JoinDialog::scanned(&mut self, read: Option<String>)` (private).
- Feature wiring: the gui's `mobile` gains `corundum-framework-gui/qr-scan`, and the **facade's** `mobile` (`crates/sapphire-framework/Cargo.toml:44`) gains `sapphire-framework-gui/qr-scan` as well. Without the second half a `sync/mobile` built on the facade alone gets no `qr-scan` and `platform::scan_qr` does not exist for it — and `cargo check -p sapphire-sync-desktop` cannot catch that, because the desktop never enables `mobile`.
- Strings: `sapphire-join-scan` = "Scan QR code" / "QRコードを読み取る"; `sapphire-join-not-invite` = "That QR code is not an invite." / "招待のQRコードではありません。"

- [ ] **Step 1: Write the failing tests** in `workspaces.rs`:
  - `a_scanned_invite_fills_the_ticket`: `scanned(Some(" sapphire:abc\n".into()))` → `ticket == "sapphire:abc"`, no error.
  - `a_code_that_is_no_invite_keeps_the_ticket_and_says_so`: ticket `"sapphire:abc"`, `scanned(Some("https://example.org".into()))` → ticket unchanged, `error == Some(Message::new("sapphire-join-not-invite"))`.
  - `a_closed_scanner_changes_nothing`: `scanned(None)` → ticket and error unchanged.
- [ ] **Step 2: Run** `cargo test -p sapphire-framework-gui --features mobile scan`. Expected: FAIL, no `scanned`.
- [ ] **Step 3: Implement.** An invite is what starts with `sapphire:` after trimming. The button sits beside Paste, shown only when `qr_scanner_available()`; the form keeps the `Pending` and polls it each frame. The field is typed `Option<corundum_framework_gui::platform::Pending<String>>`, which `platform` must re-export alongside the twelve corundum items it already re-exports (`platform/mod.rs:14-17`); `JoinDialog::ui` takes `&mut egui::Ui`, so the type has to be reachable through this crate's own `platform` module.
- [ ] **Step 4: Run the crate's tests with `--features mobile` and without.** Expected: PASS. Add `sapphire_ftl_strings_exist_in_both_languages` in the gui crate for this task's two new keys (`sapphire-join-scan`, `sapphire-join-not-invite`) and Task 3's, since nothing else checks the framework's own `sapphire.ftl` for en/ja parity — Task 4's new test covers `sync-files` only.
- [ ] **Step 5: Changelog (Added) and commit.**

### Task 3: No service to install on a phone

**Files:**
- Modify: `crates/sapphire-framework-gui/src/views/banner.rs`, `locales/{en,ja}/sapphire.ftl`

**Interfaces:**
- Produces: `platform::service_available() -> bool` (false when `app_storage()` is set, true otherwise); the banner takes the answer as a parameter of its inner function so that both are testable.
- String: `sapphire-banner-phone-server` = "Sync has stopped. It will restart on its own; if it does not, close the app and open it again." / "同期が停止しました。自動的に再起動しますが、それでも回復しない場合はアプリを閉じて開き直してください。" — the string names the in-process restart that `PhoneServer` + `serve_restarting` (Task 1, Review Focus 5) already performs, so it does not contradict Review Focus 1 or Task 6 Step 4, and it offers the relaunch only as what is left when that has failed.

- [ ] **Step 1: Write the failing test** `a_phone_is_not_offered_a_service`: with the server `Absent`, the banner drawn for a phone has the new string and no start button; for a desktop it has the button as before. Use the crate's `test_support`.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement, run the crate's tests.** Expected: PASS.
- [ ] **Step 4: Commit.**

### Task 4: One app for the desktop and the phone

**Files:**
- Create: `sync/crates/sapphire-sync-ui/{Cargo.toml,src/lib.rs}` — `src/lib.rs` is where `identity` lives, since Task 4 produces it and Task 5 Step 1 consumes it; move `sync/desktop/locales/` and `sync/desktop/assets/icons/` there
- Modify: `sync/desktop/{Cargo.toml,src/main.rs}`, `Cargo.toml` (members), `sync/crates/sapphire-sync-server/{src/lib.rs (build_serve:88, build_oneshot:72),tests/releases.rs}`

**Interfaces:**
- Produces: `sapphire_sync_ui::{App, identity}`: `pub const fn identity(version: &'static str) -> AppIdentity`; `App::new(setup: AppSetup<'_>, app: AppIdentity) -> App` implementing `eframe::App`. Its feature `package` keeps `with_package_about` for the desktop's package.
- Produces: `sapphire_sync_server::Edition::Mobile`; `Edition::releases(self) -> Option<ReleaseSource>`, `None` for `Mobile`. `build_serve` and `build_oneshot` — both in `src/lib.rs`, and in the Files list above — name a source only when there is one, so the spec's "names a source only when there is one" holds and a phone build cannot look for a desktop release.

- [ ] **Step 1: Write the failing test** `the_phone_edition_has_no_release_to_install`: `Edition::Mobile.releases().is_none()`; adjust the existing test to unwrap for the other two. Run `cargo test -p sapphire-sync-server --test releases`. Expected: FAIL.
- [ ] **Step 2: Implement the edition.** Expected: PASS.
- [ ] **Step 3: Move the app** to the UI crate with no change in what it draws, and a test there, `the_apps_strings_exist_in_both_languages` (`sync-files` in `en` and `ja`).
- [ ] **Step 4: Check the desktop**: `cargo test -p sapphire-sync-desktop -p sapphire-sync-ui -p sapphire-sync-cli`, and `cargo check -p sapphire-sync-desktop --features package`. Expected: PASS.
- [ ] **Step 5: Commit.**

### Task 5: The Android app

**Files:**
- Create: `sync/mobile/{Cargo.toml,build.rs,src/lib.rs,README.md}`, `sync/mobile/assets/{icon.svg,icon-foreground.svg}`
- Create: `sync/mobile/android/`: `build.gradle.kts`, `settings.gradle.kts`, `gradle.properties`, `build-rust.sh`, `app/build.gradle.kts`, `app/src/main/AndroidManifest.xml`, `app/src/main/res/{mipmap-anydpi-v26/ic_launcher.xml,values/ic_launcher_background.xml}`
- Modify: `Cargo.toml` (members), `.gitignore` (jniLibs, Gradle's output, the rendered icons)

**Interfaces:**
- Consumes: `PhoneServer`, `run_android` (Task 1); `App`, `identity`, `Edition::Mobile` (Task 4).
- Produces: `sapphire_sync_mobile::{options() -> MobileOptions, server() -> PhoneServer, create(AppSetup<'_>) -> Box<dyn eframe::App>}`, which iOS's entry will use; `android_main` under `cfg(target_os = "android")`.

- [ ] **Step 1: Write the crate** (`crate-type = ["cdylib", "rlib"]`; iOS adds its staticlib in its own PR; facade features `mobile`, `explorer`, `redb-store`), with the test `the_phone_serves_the_sync_app`: `options()` and `server()` build on a desktop, and `identity`'s name is `sapphire-sync`.
- [ ] **Step 2: Write the Gradle project** after corundum-framework's `demo/android` (same plugin and library versions, `play-services-code-scanner:16.1.0` and its `barcode_ui` meta-data included, and `androidx.appcompat:appcompat:1.7.1` — the demo's theme is `Theme.AppCompat.DayNight.NoActionBar`, which needs it, at `demo/android/app/build.gradle.kts:33`), with these differences: the ids above; the activity is `com.google.androidgamesdk.GameActivity` itself (no picker results to forward, so no Java); `android:allowBackup="false"`, as the device's key is in there; permissions `INTERNET`, `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`; `configChanges` also has `navigation|fontScale`; `windowSoftInputMode="adjustResize"`.
- [ ] **Step 3: `build-rust.sh`** as the demo's, with platform 26; it deletes any `.so` but `libsapphire_sync_mobile.so` from jniLibs, since cargo-ndk copies every cdylib in the graph.
- [ ] **Step 4: Icons**: the mark of `sync/docs/icon.svg`, scaled into the middle 66 of 108 units for the foreground; the background colour is `icon-macos.svg`'s tile. `build.rs` calls `corundum_framework_build::android_app_icons`.
- [ ] **Step 5: Build**: `ABIS=x86_64 sync/mobile/android/build-rust.sh --release`, then `gradle -p sync/mobile/android assembleDebug` with Gradle 8.14.3. Expected: `app/build/outputs/apk/debug/app-debug.apk`.
- [ ] **Step 6: README** (toolchain, build, install, joining, known limits) and commit.

### Task 6: See it work on the emulator

**Files:**
- Modify: whatever a finding needs, with a test where the framework is at fault; `sync/mobile/README.md` (what was verified)

- [ ] **Step 1: Start** an x86_64 AVD of API 36 (the plan was written with the `default` system image, without Play services), install the APK, open it. Expected: Files and Settings at the bottom; logcat has the renderer's line and no error.
- [ ] **Step 2: Join.** Run this branch's `sapphire-sync` on the PC with its data, config, cache and runtime directories in a temporary directory, so the user's own setup is not touched. `workspace init --sync`, `device invite`, and paste the ticket on the phone. Expected: the PC's files appear in Files.
- [ ] **Step 3: Sync both ways.** A file made on the PC appears on the phone; a rename on the phone appears on the PC; undo on the phone reverts it.
- [ ] **Step 4: Review Focus 1, 4 and 5.** Home for three minutes, edit on the PC, return: the edit arrives without a restart. Turn the screen with the join form half filled: the text stays. Change `net.discovery` and restart from Settings: the server comes back and syncs.
- [ ] **Step 5: Read every screen at phone width**, with a screenshot of each: nothing is cut off or out of reach. Fix what is.
- [ ] **Step 6: Record** what was and was not tried (QR scanning, a Japanese IME) in the README. Commit.

### Task 7: CI and docs

**Files:**
- Create: `.github/workflows/mobile-ci.yml`, `.github/scripts/android-app-run.sh`
- Modify: `.github/workflows/ci.yml` (`mobile` in the facade's feature loop), `docs/ARCHITECTURE.md`, `sync/README.md`, `sync/README.ja.md`, `sync/CONTRIBUTING.md`, `CHANGELOG.md`

- [ ] **Step 1: The workflow**, after corundum-framework's `mobile-ci.yml`, Android job alone, on pull requests that touch `crates/**`, `sync/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` or the workflow and its script: clippy with `-D warnings` for both ABIs on `sapphire-sync-mobile` and `sapphire-framework-gui` (`mobile,explorer`); the x86_64 APK; the app started on an API 36 emulator and still running 20 seconds later; screenshot, logcat and APK uploaded. It is not a required check, as the path filter would leave it pending.
- [ ] **Step 2: Docs**: the two new crates and `PhoneServer` in ARCHITECTURE; the phone app, as experimental, in both READMEs.
- [ ] **Step 3: Check it all**: `cargo fmt --check`; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`; `cargo test --workspace --all-features --locked --no-fail-fast`; ci.yml's facade-only and embedding guards; the script against the local emulator. Expected: all pass, or a failure is on the known-flaky list and passes alone.
- [ ] **Step 4: Commit.** Then superpowers:finishing-a-development-branch.
