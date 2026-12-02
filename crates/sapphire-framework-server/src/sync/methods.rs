//! The `sync.*` methods. Each acts on the server's current workspace (#215).

use std::sync::Arc;

use sapphire_backend::protocol as proto;
use sapphire_ipc::{Router, RpcError};

use crate::current::Current;
use crate::handlers::rpc_error;

/// Add `sync.enable`, `sync.disable`, `sync.status` and `workspace.join` to `router`.
///
/// `current` must have a sync runtime: a server without one does not serve `sync.*`.
pub fn sync_router(current: Arc<Current>, router: Router) -> Router {
    let enable = Arc::clone(&current);
    let join = Arc::clone(&current);
    let disable = Arc::clone(&current);
    let peers = Arc::clone(&current);
    let status = current;

    router
        .method(proto::SYNC_ENABLE, move |_| {
            let current = Arc::clone(&enable);
            async move {
                let workspace_id = current.enable_sync().await.map_err(|e| rpc_error(&e))?;
                serde_json::to_value(proto::SyncEnableResult { workspace_id })
                    .map_err(|e| RpcError::internal(e.to_string()))
            }
        })
        .method(proto::WORKSPACE_JOIN, move |ctx| {
            let current = Arc::clone(&join);
            async move {
                let p: proto::WorkspaceJoinParams = serde_json::from_value(ctx.params)
                    .map_err(|e| RpcError::invalid_params(format!("bad parameters: {e}")))?;
                let workspace_id = current
                    .join(&p.ticket, &p.dir, p.device_name.as_deref(), p.claim)
                    .await
                    .map_err(|e| rpc_error(&e))?;
                serde_json::to_value(proto::SyncEnableResult { workspace_id })
                    .map_err(|e| RpcError::internal(e.to_string()))
            }
        })
        .method(proto::SYNC_DISABLE, move |_| {
            let current = Arc::clone(&disable);
            async move {
                current.disable_sync().await.map_err(|e| rpc_error(&e))?;
                serde_json::to_value(proto::Ack {}).map_err(|e| RpcError::internal(e.to_string()))
            }
        })
        .method(proto::SYNC_PEERS, move |_| {
            let current = Arc::clone(&peers);
            async move {
                let status = current.status().await;
                let (Some(runtime), Some(workspace_id)) = (current.sync(), status.workspace_id)
                else {
                    return Err(rpc_error(&crate::error::Error::NotSynced));
                };
                let peers = runtime.peers(workspace_id).map_err(|e| rpc_error(&e))?;
                serde_json::to_value(peers).map_err(|e| RpcError::internal(e.to_string()))
            }
        })
        .method(proto::SYNC_STATUS, move |_| {
            let current = Arc::clone(&status);
            async move {
                // Never fails on account of the bridge: a status call that errored when the
                // bridge was down would read as an outage of the app server itself.
                serde_json::to_value(current.status().await)
                    .map_err(|e| RpcError::internal(e.to_string()))
            }
        })
}

impl From<crate::sync::SyncStatus> for proto::SyncStatusResult {
    fn from(status: crate::sync::SyncStatus) -> Self {
        proto::SyncStatusResult {
            enabled: status.enabled,
            workspace_id: status.workspace_id,
            peers: status.peers,
            paused: status.paused,
            last_error: status.last_error,
            bridge_available: status.bridge_available,
            topology: status.topology,
            embedding: status.embedding,
            pending_delivery: status.pending_delivery,
            acknowledging_peers: status.acknowledging_peers,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support;
    use sapphire_ipc::{Client, ClientInfo, Connection, ManagedBy, ServerInfo, serve};
    use sapphire_workspace::{AppContext, AppKind};
    use std::ffi::OsString;
    use std::path::PathBuf;

    static CTX: AppContext = AppContext::new("sapphire-syncmethods");

    /// The env vars `CTX.init` reads.
    const DIR_VARS: [&str; 3] = [
        "SAPPHIRE_SYNCMETHODS_CACHE_DIR",
        "SAPPHIRE_SYNCMETHODS_DATA_DIR",
        "SAPPHIRE_SYNCMETHODS_CONFIG_DIR",
    ];

    /// Points the context's directories at the test's scratch tree, and restores the
    /// previous values when dropped — including while unwinding from a panic.
    struct EnvGuard {
        previous: [Option<OsString>; 3],
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: `self._lock` still serialises the environment; it is dropped only
            // after this method returns.
            for (name, previous) in DIR_VARS.iter().zip(self.previous.iter_mut()) {
                match previous.take() {
                    Some(value) => unsafe { std::env::set_var(name, value) },
                    None => test_support::remove(name),
                }
            }
        }
    }

    /// A server exposing only the sync namespace, plus a workspace root.
    ///
    /// The environment lock is held for the whole test, as in the crate's other test
    /// modules: the context is a `static` shared by this binary, and every env mutation in
    /// these tests goes through `test_support` for that reason.
    struct Fixture {
        _tmp: tempfile::TempDir,
        _env: EnvGuard,
        root: PathBuf,
        client: Client,
    }

    /// [`bare`], with its workspace selected.
    async fn fixture() -> Fixture {
        let f = bare().await;
        let _: proto::CurrentWorkspace = f
            .client
            .call(
                proto::WORKSPACE_SELECT,
                proto::WorkspaceSelectParams {
                    dir: f.root.clone(),
                },
            )
            .await
            .unwrap();
        f
    }

    async fn bare() -> Fixture {
        let lock = test_support::lock();
        let tmp = tempfile::tempdir().unwrap();
        let previous = DIR_VARS.map(std::env::var_os);
        // SAFETY (via `test_support::set`): `lock` serialises every read and write of the
        // process environment in this test binary, and it is held until `drop` has restored
        // the old values.
        for (name, dir) in DIR_VARS
            .iter()
            .zip(["cache", "data", "config"].map(|cat| tmp.path().join(cat)))
        {
            test_support::set(name, &dir);
        }
        let env = EnvGuard {
            previous,
            _lock: lock,
        };
        CTX.init(AppKind::Server);

        let root = tmp.path().join("ws");
        std::fs::create_dir_all(root.join(".sapphire-syncmethods")).unwrap();
        let root = root.canonicalize().unwrap();

        let runtime = crate::sync::testing::lone_runtime(&CTX, &tmp.path().join("node"));
        let current = Arc::new(crate::current::Current::new(
            &CTX,
            Arc::new(crate::host::WorkspaceHost::new(&CTX)),
            Some(runtime),
            crate::selection::SelectionFile::at(tmp.path().join("workspace.toml")),
        ));
        let router = Arc::new(sync_router(
            Arc::clone(&current),
            crate::current::current_methods(current, sapphire_ipc::Router::new()),
        ));

        let (client_conn, server_conn) = Connection::pair();
        tokio::spawn(async move {
            let info = ServerInfo {
                version: "0.0.0".into(),
                api: sapphire_backend::protocol::API_VERSION,
                app_api: None,
                pid: std::process::id(),
                managed_by: ManagedBy::Service,
            };
            let _ = serve(server_conn, router, "sapphire-syncmethods", info).await;
        });
        let info = ClientInfo {
            kind: "cli".into(),
            version: "0.0.0".into(),
            api: sapphire_backend::protocol::API_VERSION,
            app_api: None,
            pid: std::process::id(),
        };
        let (client, _) = Client::handshake(client_conn, "sapphire-syncmethods", info)
            .await
            .unwrap();
        Fixture {
            _tmp: tmp,
            _env: env,
            root,
            client,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn enabling_returns_the_workspace_id() {
        let f = fixture().await;
        let result: proto::SyncEnableResult = f
            .client
            .call(proto::SYNC_ENABLE, serde_json::json!({}))
            .await
            .unwrap();
        assert!(!result.workspace_id.to_string().is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn status_before_enabling_reports_disabled() {
        let f = fixture().await;
        let status: proto::SyncStatusResult = f
            .client
            .call(proto::SYNC_STATUS, serde_json::json!({}))
            .await
            .unwrap();
        assert!(!status.enabled);
        assert!(status.workspace_id.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn status_after_enabling_reports_the_same_id() {
        let f = fixture().await;
        let enabled: proto::SyncEnableResult = f
            .client
            .call(proto::SYNC_ENABLE, serde_json::json!({}))
            .await
            .unwrap();
        let status: proto::SyncStatusResult = f
            .client
            .call(proto::SYNC_STATUS, serde_json::json!({}))
            .await
            .unwrap();

        assert!(status.enabled);
        assert_eq!(status.workspace_id, Some(enabled.workspace_id));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn disabling_an_unsynced_workspace_is_not_an_error() {
        let f = fixture().await;
        let _: proto::Ack = f
            .client
            .call(proto::SYNC_DISABLE, serde_json::json!({}))
            .await
            .expect("disabling what was never enabled is fine");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn without_a_workspace_sync_is_an_invalid_parameter() {
        let f = bare().await;
        let err = f
            .client
            .call::<_, proto::SyncEnableResult>(proto::SYNC_ENABLE, serde_json::json!({}))
            .await
            .unwrap_err();
        match err {
            sapphire_ipc::Error::Rpc(e) => {
                assert_eq!(e.code, sapphire_ipc::codes::INVALID_PARAMS, "{}", e.message);
                assert!(e.message.contains("workspace select"), "{}", e.message);
            }
            other => panic!("got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn enabling_is_remembered_and_selecting_again_resumes_it() {
        let f = fixture().await;
        let _: proto::SyncEnableResult = f
            .client
            .call(proto::SYNC_ENABLE, serde_json::json!({}))
            .await
            .unwrap();
        let saved = std::fs::read_to_string(f._tmp.path().join("workspace.toml")).unwrap();
        assert!(saved.contains("sync = true"), "{saved}");
        // The workspace now has a sync id, so selecting it turns sync on by itself.
        let _: proto::Ack = f
            .client
            .call(proto::SYNC_DISABLE, serde_json::json!({}))
            .await
            .unwrap();
        let again: proto::CurrentWorkspace = f
            .client
            .call(
                proto::WORKSPACE_SELECT,
                proto::WorkspaceSelectParams {
                    dir: f.root.clone(),
                },
            )
            .await
            .unwrap();
        assert!(again.sync.enabled);
    }
}
