//! Test helpers for `SyncRuntime`: a transport that can hang, and a runtime alone on its
//! network.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use grain_id::GrainId;

/// A loopback transport whose workspace opens can be made to hang, as a peer that never
/// answers does: for tests of the runtime's timeouts.
pub struct HangingTransport {
    inner: sapphire_framework_net::peer::LoopbackTransport,
    hang: std::sync::atomic::AtomicBool,
}

impl HangingTransport {
    /// `inner`, answering as usual until [`hang`](Self::hang).
    pub fn new(inner: sapphire_framework_net::peer::LoopbackTransport) -> HangingTransport {
        HangingTransport {
            inner,
            hang: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// From now on, every workspace open waits for ever.
    pub fn hang(&self) {
        self.hang.store(true, Ordering::Relaxed);
    }
}

#[async_trait::async_trait]
impl sapphire_framework_net::peer::PeerTransport for HangingTransport {
    async fn open(
        &self,
        node_id: &str,
        workspace_id: GrainId,
    ) -> sapphire_framework_net::Result<sapphire_framework_net::peer::BoxedStream> {
        if self.hang.load(Ordering::Relaxed) {
            std::future::pending::<()>().await;
        }
        self.inner.open(node_id, workspace_id).await
    }

    async fn open_pairing(
        &self,
        node_addr: &[u8],
    ) -> sapphire_framework_net::Result<sapphire_framework_net::peer::BoxedStream> {
        self.inner.open_pairing(node_addr).await
    }

    async fn open_hello(
        &self,
        node_id: &str,
        workspace_id: GrainId,
    ) -> sapphire_framework_net::Result<sapphire_framework_net::peer::BoxedStream> {
        self.inner.open_hello(node_id, workspace_id).await
    }

    async fn accept(
        &self,
    ) -> sapphire_framework_net::Result<sapphire_framework_net::peer::Inbound> {
        self.inner.accept().await
    }

    fn node_id(&self) -> String {
        self.inner.node_id()
    }

    fn is_connected(&self, node_id: &str) -> bool {
        self.inner.is_connected(node_id)
    }
}

/// A sync runtime for `ctx` on a loopback node of its own, alone on its network, keeping its
/// node files in `data_dir`: for a test that needs sync mounted, with no peer to reach.
pub fn lone_runtime(
    ctx: &'static sapphire_workspace::AppContext,
    data_dir: &std::path::Path,
) -> Arc<super::SyncRuntime> {
    std::fs::create_dir_all(data_dir).expect("the node's directory");
    let net = sapphire_framework_net::peer::LoopbackNetwork::new();
    let node = super::Node::new(ctx, Arc::new(net.transport("lone")), data_dir);
    Arc::new(super::SyncRuntime::new(ctx, Arc::new(node)))
}
