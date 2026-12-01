//! This app's own iroh endpoint (#442), bound when the server starts serving.
//!
//! [`AppServer::p2p`](crate::AppServer::p2p) builds the sync runtime at once, so an
//! application can read sync state from it before `run` (#250). The endpoint itself is bound
//! by `run`, which is async and reports a key that cannot be read or a socket that cannot be
//! bound before the server serves. Until then the transport opens nothing and accepts
//! nothing.

use std::path::{Path, PathBuf};

use grain_id::GrainId;
use sapphire_framework_net::iroh::IrohTransport;
use sapphire_framework_net::net::NetConfig;
use sapphire_framework_net::peer::{BoxedStream, Inbound, PeerTransport};
use sapphire_framework_net::{Error, Protocols, Result, relay};
use sapphire_workspace::AppContext;
use tokio::sync::OnceCell;

use crate::sync::node::NODE_KEY_FILE;

/// An iroh transport bound on first use by [`bind`](Self::bind).
pub(crate) struct LazyIroh {
    key: PathBuf,
    prefix: &'static str,
    bound: OnceCell<IrohTransport>,
}

impl LazyIroh {
    /// `ctx`'s endpoint, its key at `<data_dir>/node.key`. Binds nothing yet.
    pub(crate) fn new(ctx: &'static AppContext, data_dir: &Path) -> LazyIroh {
        LazyIroh {
            key: data_dir.join(NODE_KEY_FILE),
            prefix: ctx.protocol_prefix(),
            bound: OnceCell::new(),
        }
    }

    /// Bind the endpoint with this device's `[net]` and what the workspace announces, once;
    /// later calls find it bound.
    pub(crate) async fn bind(&self, net: &NetConfig, announced: Option<&NetConfig>) -> Result<()> {
        self.bound
            .get_or_try_init(|| async {
                if let Some(dir) = self.key.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let protocols = Protocols::new(self.prefix)?;
                let relays = relay::merge_relays(net, announced)?;
                let transport = IrohTransport::new(&self.key, &protocols, net, &relays).await?;
                tracing::info!(node_id = %transport.node_id(), "bound the sync endpoint");
                Ok::<_, Error>(transport)
            })
            .await?;
        Ok(())
    }

    fn bound(&self) -> Result<&IrohTransport> {
        self.bound
            .get()
            .ok_or_else(|| Error::Peer("the sync endpoint is not bound yet".to_owned()))
    }
}

#[async_trait::async_trait]
impl PeerTransport for LazyIroh {
    async fn open(&self, node_id: &str, workspace_id: GrainId) -> Result<BoxedStream> {
        self.bound()?.open(node_id, workspace_id).await
    }

    async fn open_pairing(&self, node_addr: &[u8]) -> Result<BoxedStream> {
        self.bound()?.open_pairing(node_addr).await
    }

    async fn open_hello(&self, node_id: &str, workspace_id: GrainId) -> Result<BoxedStream> {
        self.bound()?.open_hello(node_id, workspace_id).await
    }

    async fn accept(&self) -> Result<Inbound> {
        self.bound()?.accept().await
    }

    fn node_id(&self) -> String {
        self.bound
            .get()
            .map(PeerTransport::node_id)
            .unwrap_or_default()
    }

    fn ticket_addr(&self) -> Result<Vec<u8>> {
        self.bound()?.ticket_addr()
    }

    fn is_connected(&self, node_id: &str) -> bool {
        self.bound
            .get()
            .is_some_and(|transport| transport.is_connected(node_id))
    }

    async fn close(&self) {
        if let Some(transport) = self.bound.get() {
            transport.close().await;
        }
    }
}
