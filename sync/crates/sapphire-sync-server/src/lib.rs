//! sapphire-sync's app server: what `sapphire-sync serve` runs, in either
//! edition. A library, not a binary of its own: the server is set up with the
//! same `sapphire-sync` command that runs it (`sapphire-sync-cli`), so there is
//! no separate server command to tell from the client's.
//!
//! Two builders, sync-less for one-shot verbs and sync-mounted for serve:
//!
//! - [`build_oneshot`] hands every one-shot framework verb that needs a server
//!   (`service`, `update`) a bare [`AppServer`] — `dispatch` needs only the app
//!   name and the service spec, and a CLI invocation has no use for a node.
//!   A `status` on a host without a server answers the framework's "no
//!   sapphire-sync server is running" and exits 1; a `workspace init` likewise
//!   reports the absent server.
//! - [`build_serve`] additionally syncs over the app's own endpoint
//!   ([`AppServer::p2p`], #442), bound when the server starts serving, plus the
//!   app's own status rows with [`AppServer::status_rows`]: one row per synced
//!   workspace, rendered per report from the live runtime. `serve` calls it once
//!   per round of `serve_restarting`, so a `server.restart` gets a fresh runtime.
//!
//! The IPC endpoint, the stop channel and the signals are `run()`'s business
//! in both paths; the app installs nothing there.

use std::path::Path;
use std::sync::Arc;

use sapphire_sync_core::CTX;
use sapphire_sync_core::framework::server::{AppServer, ReleaseSource, Settings};

mod status;

pub use status::status_rows;

/// The version the server reports, and the command line's clients name: the
/// editions and this library share it (release-plz.toml).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Which edition runs the server: the release file `update` installs is the
/// edition's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    /// `sapphire-sync-headless`, the command line alone.
    Headless,
    /// `sapphire-sync-desktop`, the desktop app.
    Desktop,
}

impl Edition {
    /// Where the edition's releases are published: what `update` installs
    /// from, and where the server looks once a day for a newer one. Both are
    /// in the framework's shared `v{version}` release (release-sync.yml), as
    /// `<crate>-<os>-<arch>`; only the headless edition is on crates.io.
    pub fn releases(self) -> ReleaseSource {
        let source = ReleaseSource::github("sapphire-turtle", "sapphire-framework");
        match self {
            Edition::Headless => source
                .asset("sapphire-sync-headless")
                .cargo_crate("sapphire-sync-headless"),
            Edition::Desktop => source.asset("sapphire-sync-desktop"),
        }
    }
}

/// The app's server for one-shot verbs: an `AppServer` with nothing mounted.
///
/// Every [`FrameworkCommand`] except `Serve` dispatches with this as its
/// builder; the framework calls it only for the verbs that read the server
/// (`service_spec()`, what a service manager starts). The others connect to a
/// *running* server over IPC themselves. The app has no settings of its own,
/// so `_settings` holds the framework's alone and nothing here reads them.
///
/// [`FrameworkCommand`]: sapphire_sync_core::framework::server::FrameworkCommand
pub fn build_oneshot(_settings: &Settings, edition: Edition) -> AppServer {
    AppServer::new(&CTX, VERSION).releases(edition.releases())
}

/// The app's embedded server: sync runtime, `AppServer`.
///
/// Sync is mounted with [`AppServer::p2p`]: the app's own endpoint, bound when
/// [`AppServer::run`] starts serving (#442).
/// The app's own status rows are mounted with [`AppServer::status_rows`] —
/// built from the same runtime, so a report reads the live sync state. The
/// server reports the app's API version (`sapphire-sync-api`) in the
/// handshake, so a client that names another is refused.
///
/// A new runtime per call: the framework's `serve_restarting` builds a server
/// per round, and a server stops the runtime it was given when it stops. `exe`
/// is this executable, looked up once by the caller; `edition` the one it is.
pub fn build_serve(_settings: &Settings, exe: &Path, edition: Edition) -> AppServer {
    let _ = exe;
    let server = AppServer::new(&CTX, VERSION)
        .releases(edition.releases())
        .app_api(sapphire_sync_api::API_VERSION)
        .p2p();
    let runtime = Arc::clone(server.sync_runtime().expect("p2p mounts a runtime"));
    server.status_rows(status_rows(runtime))
}
