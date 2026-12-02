//! The cached connection to the app server, and turning failures into [`Conn`] states.

use std::sync::Arc;
use std::time::Duration;

use sapphire_backend::protocol as proto;
use sapphire_bridge_api::settings::EntryValue;
use sapphire_bridge_api::{CONFIG_LIST, ConfigListParams, ConfigListResult};
use sapphire_ipc::{Client, ClientInfo};

use super::types::{ClientConfig, Conn, GuiValues, ServerState};

/// What a failure means for the display.
pub fn classify<T>(err: &sapphire_ipc::Error) -> Conn<T> {
    match err {
        sapphire_ipc::Error::NotRunning(_) => Conn::Absent,
        sapphire_ipc::Error::ApiVersionMismatch { .. }
        | sapphire_ipc::Error::AppApiVersionMismatch { .. }
        | sapphire_ipc::Error::VersionMismatch { .. } => Conn::Incompatible(err.to_string()),
        other => Conn::Error(other.to_string()),
    }
}

/// The message for a process that did not answer within `limit`.
pub(crate) fn unanswered(process: &str, limit: Duration) -> String {
    if limit.as_millis() < 1000 {
        format!("{process} did not answer within {} ms", limit.as_millis())
    } else {
        format!("{process} did not answer within {} s", limit.as_secs())
    }
}

/// Whether a call that failed with `err` leaves the connection unfit. An RPC error is an
/// answer: the server is there and refused. Anything else — the connection closed, a frame
/// that would not decode — is the connection's own failure.
pub(crate) fn drops_connection(err: &sapphire_ipc::Error) -> bool {
    !matches!(err, sapphire_ipc::Error::Rpc(_))
}

/// `result`, with a refusal read as nothing to show: a method an older server lacks, a
/// workspace without a ledger. A failed connection stays an error.
fn optional<T>(result: sapphire_ipc::Result<T>) -> sapphire_ipc::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(sapphire_ipc::Error::Rpc(_)) => Ok(None),
        Err(err) => Err(err),
    }
}

/// The effective value of each of the window's settings (`gui.*`).
async fn gui_values(c: &Client) -> sapphire_ipc::Result<GuiValues> {
    let listed: Option<ConfigListResult> =
        optional(c.call(CONFIG_LIST, ConfigListParams { scope: None }).await)?;
    Ok(listed
        .map(|listed| {
            listed
                .entries
                .into_iter()
                .filter(|e| e.key.starts_with("gui."))
                .filter_map(|e| match e.value {
                    EntryValue::Value(value) => Some((e.key, value)),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The one cached connection, to the app server. A call that fails other than with the
/// server's answer drops it, so the next refresh reconnects — and finds the server gone,
/// or back.
#[derive(Default)]
pub(crate) struct Connections {
    app: Option<Arc<Client>>,
}

impl Connections {
    /// The cached connection itself; `None` until [`app`](Self::app) has connected.
    pub(crate) fn app_client(&self) -> Option<Arc<Client>> {
        self.app.clone()
    }

    /// The connection, made if there is none: `None` when no server runs.
    pub(crate) async fn app(
        &mut self,
        cfg: &ClientConfig,
    ) -> sapphire_ipc::Result<Option<Arc<Client>>> {
        if self.app.is_none() {
            let info = ClientInfo {
                kind: "gui".to_owned(),
                version: cfg.app.version.to_owned(),
                api: proto::API_VERSION,
                app_api: None,
                pid: std::process::id(),
            };
            self.app = sapphire_ipc::connect_or_absent(&cfg.endpoints.app, cfg.app.app_name, info)
                .await?
                .map(|(client, _)| Arc::new(client));
        }
        Ok(self.app.clone())
    }

    pub(crate) fn drop_app(&mut self) {
        self.app = None;
    }

    /// Ask the app server everything the views show.
    pub(crate) async fn fetch_server(&mut self, cfg: &ClientConfig) -> Conn<ServerState> {
        let result = tokio::time::timeout(cfg.fetch_timeout, async {
            let Some(c) = self.app(cfg).await? else {
                return Ok(None);
            };
            let none = serde_json::json!({});
            let info: proto::StatusReport = c.call(proto::SERVER_INFO, &none).await?;
            let current: proto::WorkspaceCurrentResult =
                c.call(proto::WORKSPACE_CURRENT, &none).await?;
            // A server older than `server.update` has no such method: the banner says nothing.
            let update: Option<proto::UpdateStatus> =
                optional(c.call(proto::SERVER_UPDATE, &none).await)?;
            let (devices, peers) = match &current.workspace {
                Some(workspace) => {
                    let devices: Option<proto::DeviceListResult> =
                        optional(c.call(proto::DEVICE_LIST, &none).await)?;
                    let peers: Option<proto::PeersResult> = if workspace.sync.enabled {
                        optional(c.call(proto::SYNC_PEERS, &none).await)?
                    } else {
                        None
                    };
                    (devices.map(|d| d.devices), peers)
                }
                None => (None, None),
            };
            let embed: Option<proto::EmbedInfoResult> =
                optional(c.call(proto::EMBED_INFO, &none).await)?;
            let gui = gui_values(&c).await?;
            Ok::<_, sapphire_ipc::Error>(Some(ServerState {
                info,
                current: current.workspace,
                update,
                devices,
                peers,
                embed,
                gui,
            }))
        })
        .await;
        match result {
            Ok(Ok(Some(state))) => Conn::Up(state),
            Ok(Ok(None)) => Conn::Absent,
            Ok(Err(err)) => {
                self.drop_app();
                classify(&err)
            }
            Err(_) => {
                self.drop_app();
                Conn::Error(unanswered(cfg.app.app_name, cfg.fetch_timeout))
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sapphire_ipc::{Connection, ManagedBy, Router, RpcError, ServerInfo};

    /// A configuration whose endpoint nothing listens on: a test hands [`Connections`] its
    /// connection instead.
    pub(crate) fn config() -> ClientConfig {
        let dir = std::path::PathBuf::from("/run");
        ClientConfig {
            app: super::super::AppIdentity {
                app_name: "app",
                version: "0",
            },
            endpoints: super::super::Endpoints {
                app: sapphire_ipc::Endpoint::in_dir("a", dir),
            },
            service_exes: super::super::ServiceExes { app: "/a".into() },
            refresh: Duration::from_secs(2),
            fetch_timeout: Duration::from_secs(5),
            command_timeout: Duration::from_secs(5),
            install_timeout: Duration::from_secs(5),
        }
    }

    /// Connections holding an app server that refuses every one of `methods`.
    pub(crate) async fn over_a_refusing_server(methods: &[&'static str]) -> Connections {
        let router = methods.iter().fold(Router::new(), |r, &m| {
            r.method(m, |_| async {
                Err(RpcError::internal("the server said no"))
            })
        });
        let (client_conn, server_conn) = Connection::pair();
        tokio::spawn(async move {
            let info = ServerInfo {
                version: "0".into(),
                api: proto::API_VERSION,
                app_api: None,
                pid: std::process::id(),
                managed_by: ManagedBy::Spawned,
            };
            let _ = sapphire_ipc::serve(server_conn, Arc::new(router), "app", info).await;
        });
        let info = ClientInfo {
            kind: "gui".into(),
            version: "0".into(),
            api: proto::API_VERSION,
            app_api: None,
            pid: std::process::id(),
        };
        let (client, _) = Client::handshake(client_conn, "app", info).await.unwrap();
        Connections {
            app: Some(Arc::new(client)),
        }
    }

    /// Whether `conns` still holds its connection.
    pub(crate) fn holds_app(conns: &Connections) -> bool {
        conns.app.is_some()
    }

    #[test]
    fn classify_maps_api_mismatch_to_incompatible() {
        let err = sapphire_ipc::Error::ApiVersionMismatch {
            running: 1,
            ours: 2,
            server_version: "0.1.0".into(),
        };
        match classify::<()>(&err) {
            Conn::Incompatible(msg) => assert_eq!(msg, err.to_string()),
            other => panic!("expected Incompatible, got {other:?}"),
        }
        let err = sapphire_ipc::Error::VersionMismatch { ours: 1, theirs: 2 };
        assert!(matches!(classify::<()>(&err), Conn::Incompatible(_)));
    }

    #[test]
    fn classify_maps_not_running_to_absent_and_the_rest_to_error() {
        assert!(matches!(
            classify::<()>(&sapphire_ipc::Error::NotRunning("x".into())),
            Conn::Absent
        ));
        assert!(matches!(
            classify::<()>(&sapphire_ipc::Error::Closed),
            Conn::Error(_)
        ));
    }

    #[test]
    fn a_refusal_is_nothing_to_show_and_a_broken_connection_an_error() {
        let refused: sapphire_ipc::Result<u8> =
            Err(sapphire_ipc::Error::Rpc(RpcError::internal("no ledger")));
        assert!(matches!(optional(refused), Ok(None)));
        let closed: sapphire_ipc::Result<u8> = Err(sapphire_ipc::Error::Closed);
        assert!(optional(closed).is_err());
        assert!(matches!(optional(Ok(3u8)), Ok(Some(3))));
    }
}
