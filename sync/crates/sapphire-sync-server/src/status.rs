//! The status rows the app's server reports.
//!
//! Status is the framework's report; the app only injects rows.

use std::path::Path;
use std::sync::Arc;

use sapphire_sync_core::framework::server::{StatusRow, SyncRuntime, SyncStatus};

/// The status rows the app's server reports, for the framework's
/// [`AppServer::status_rows`](sapphire_sync_core::framework::server::AppServer::status_rows).
///
/// The framework's status report renders the app's rows after its own fields,
/// calling this once per report. Every workspace the runtime syncs gets one
/// row — `synced as <id>, N peer(s)`, the workgroup's device count minus this
/// host per the framework's convention, and `paused: <reason>` appended when
/// replication is paused. A workspace that is not synced has no row: the
/// framework's own `workspace show` already reports the server's workspace
/// and whether it syncs.
pub fn status_rows(runtime: Arc<SyncRuntime>) -> Arc<dyn Fn() -> Vec<StatusRow> + Send + Sync> {
    Arc::new(move || {
        // The closure is sync (the framework calls it from a sync context),
        // the runtime's state is async: step onto a blocking thread and poll
        // the calls there. The app's runtimes are always multi-thread —
        // the command line's (`sapphire_sync_cli::run`) and the tests' — where `block_in_place` is legal; on a
        // current-thread runtime it would panic, and the app has none.
        tokio::task::block_in_place(|| {
            let handle = tokio::runtime::Handle::current();
            let mut roots = handle.block_on(runtime.roots());
            // The runtime holds its roots in a map; report them in a stable
            // order.
            roots.sort();
            roots
                .iter()
                .filter_map(|root| {
                    let status = handle.block_on(runtime.status(root));
                    status.enabled.then(|| row_for(root, &status))
                })
                .collect()
        })
    })
}

/// The row one synced workspace renders as.
fn row_for(root: &Path, status: &SyncStatus) -> StatusRow {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());
    let id = status
        .workspace_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "-".into());
    let mut value = format!("synced as {id}, {}", peers_text(status.peers));
    if let Some(paused) = &status.paused {
        value.push_str(&format!(", paused: {paused}"));
    }
    StatusRow { name, value }
}

/// `N peer(s)`, singular for one — the framework's own pluralisation.
fn peers_text(peers: usize) -> String {
    format!("{peers} peer{}", if peers == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synced_workspace_renders_its_id_and_peers() {
        let status = SyncStatus {
            enabled: true,
            workspace_id: None,
            peers: 1,
            paused: Some("MissingRoot".into()),
            last_error: None,
            bridge_available: true,
            topology: Default::default(),
            embedding: None,
            pending_delivery: false,
            acknowledging_peers: 0,
        };
        let row = row_for(Path::new("/w/notes"), &status);
        assert_eq!(row.name, "notes");
        assert_eq!(row.value, "synced as -, 1 peer, paused: MissingRoot");
    }
}
