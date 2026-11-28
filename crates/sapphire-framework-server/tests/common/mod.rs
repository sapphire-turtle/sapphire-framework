//! Complete hosts, built from the real pieces.
//!
//! A *host* is an app server, its sync node and a workspace: everything a machine runs.
//! Two of them on one [`LoopbackNetwork`] are the whole architecture in miniature — client →
//! app server → its node → peer node → peer app server → files — which is what
//! `converge.rs` exercises (#442).
//!
//! Each host also runs a bridge of its own, on a network of its own, for what still goes
//! through one until the embedder and its pages move into the app server: embedding, and the
//! relayed `bridge.*` and `embed.*` methods. Sync never touches it.
//!
//! Every piece is in this process rather than spawned: two hosts cannot hold two values of
//! one process environment.
//!
//! Each test file is its own crate, so a fixture one of them does not use is reported as
//! dead code.
#![allow(dead_code)]

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use grain_id::GrainId;
use sapphire_backend::protocol as proto;
use sapphire_backend::protocol::PeersResult;
use sapphire_bridge_client::BridgeClient;
use sapphire_framework_bridge::{Bridge, BridgeDir, NetConfig, serve_restarting};
use sapphire_framework_net::hello::HelloTiming;
pub use sapphire_framework_net::peer::LoopbackNetwork;
use sapphire_framework_server::sync::node::devices_dir;
use sapphire_framework_server::{AppServer, BridgeConnector, Node, Settings, SyncRuntime};
use sapphire_ipc::{Client, ClientInfo, Endpoint, connect_or_absent};
use sapphire_registry::Devices;
use sapphire_workspace::AppContext;

/// The node id of the first host: 64 lowercase hex digits, as the ledger wants them.
pub const NODE_A: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
/// The node id of the second host.
pub const NODE_B: &str = "b1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
/// The node id of a third host: the middle host, or an unreachable one.
pub const NODE_S: &str = "c1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
/// The node id of a fourth host, for the star topology.
pub const NODE_C: &str = "d1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

/// The version every side reports, so a client and a server always agree.
pub const VERSION: &str = "0.0.0";

/// The application both hosts serve.
///
/// One name is right: the marker directory, the sync identity and the registration are all
/// keyed by it, and two hosts syncing one workspace are two servers of one application.
pub static CTX: AppContext = AppContext::new("sapphire-converge");

/// The application's directories, made once for this whole test binary.
///
/// [`AppContext`] is a process-wide `static` and its directories are first-writer-wins, so
/// one scratch tree has to serve every host and every test in this binary. Sharing it is
/// safe: a workspace's cache is `<cache>/<uuid>/`, and the uuid is derived from the root
/// path, so no two workspaces — on one host or on two — land on the same cache directory.
pub fn ctx() -> &'static AppContext {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| tempfile::tempdir().expect("a scratch tree"));
    // Idempotent: only the first call takes effect, and every call passes the same paths.
    CTX.set_cache_dir(dir.path().join("cache"));
    CTX.set_data_dir(dir.path().join("data"));
    CTX.set_config_dir(dir.path().join("config"));
    &CTX
}

/// One machine: its app server, its sync node, its workspace — and its bridge, for
/// embedding and the relayed pages.
pub struct Host {
    /// Kept for the host's whole life: [`Host::restart`] brings the processes back against
    /// these same directories. An `Option` because `restart` moves it into the rebuilt host,
    /// and [`Drop`] forbids moving a field out directly.
    tmp: Option<tempfile::TempDir>,
    /// This host's node id, so a restart rejoins the loopback network under the same name.
    node_id: String,
    /// The name its device record carries.
    device_name: String,
    /// The workspace root. Named `ws` because every RPC that names a workspace names it.
    pub ws: PathBuf,
    /// Where this host's sockets live.
    runtime_dir: PathBuf,
    /// This host's connection to its own app server: the "client" end of the picture.
    pub client: Client,
    /// The network this host was built on, so a test can read its frame counters.
    net: LoopbackNetwork,
    /// This host's connection to its own bridge, for the relay tests.
    bridge_client: Arc<BridgeClient>,
    /// The sync runtime, held so a stopped host can drop it and release the replica store.
    runtime: Option<Arc<SyncRuntime>>,
    server: Option<tokio::task::JoinHandle<sapphire_framework_server::Result<()>>>,
    /// The bridge runs on its own runtime, because a bridge is its own process: dropping
    /// the runtime is the only thing that closes the connections it accepted.
    bridge: Option<tokio::runtime::Runtime>,
    /// The embedding provider its bridge serves, kept so a restart serves it again.
    embed: Option<Arc<dyn sapphire_framework_bridge::EmbedProvider>>,
    /// Whether the app server runs under `serve_restarting`, so `server.restart` rebuilds
    /// it in place.
    restarting: bool,
}

/// How often the hosts say Hello, and how long silence means gone: short, so an election
/// settles in well under a second instead of the field's default.
pub const HELLO_TIMING: HelloTiming = HelloTiming {
    interval: Duration::from_millis(100),
    dead: Duration::from_millis(600),
};

/// A fresh host, with an app server of its own and sync wired but not enabled.
///
/// Its device has priority 0, so it never stands for election: hosts built this way sync as
/// a full mesh, which is what every test written before the star topology expects.
pub async fn start_host(net: &LoopbackNetwork, node_id: &str, device_name: &str) -> Host {
    start_host_with_priority(net, node_id, device_name, 0).await
}

/// A fresh host whose own device record carries `priority`.
///
/// The priority is written before anything copies the record, so a later [`introduce_all`]
/// carries it into the other hosts' ledgers, and before the server starts, so its Hellos
/// carry it from the first one.
pub async fn start_host_with_priority(
    net: &LoopbackNetwork,
    node_id: &str,
    device_name: &str,
    priority: u8,
) -> Host {
    build(
        net,
        node_id,
        device_name,
        priority,
        None,
        tempfile::tempdir().expect("a host tree"),
        false,
    )
    .await
}

/// A fresh host whose bridge embeds with `provider`, at `priority`.
pub async fn start_host_embedding(
    net: &LoopbackNetwork,
    node_id: &str,
    device_name: &str,
    priority: u8,
    provider: Arc<dyn sapphire_framework_bridge::EmbedProvider>,
) -> Host {
    build(
        net,
        node_id,
        device_name,
        priority,
        Some(provider),
        tempfile::tempdir().expect("a host tree"),
        false,
    )
    .await
}

/// A fresh host like [`start_host`], its app server run by `serve_restarting`: it answers
/// `server.restart` by rebuilding itself, sync runtime and all, in place. The fixture holds
/// no runtime of its own ([`Host::runtime`] is `None`), so nothing here pins the replica
/// store across a restart.
pub async fn start_host_restarting(
    net: &LoopbackNetwork,
    node_id: &str,
    device_name: &str,
) -> Host {
    build(
        net,
        node_id,
        device_name,
        0,
        None,
        tempfile::tempdir().expect("a host tree"),
        true,
    )
    .await
}

/// Hosts with the given `(node id, device name, priority)`, introduced to one another with
/// one shared workspace, and sync enabled on each.
pub async fn star_hosts(net: &LoopbackNetwork, spec: &[(&str, &str, u8)]) -> Vec<Host> {
    let mut hosts = Vec::new();
    for (node, name, priority) in spec {
        hosts.push(start_host_with_priority(net, node, name, *priority).await);
    }
    let refs: Vec<&Host> = hosts.iter().collect();
    introduce_all(&refs);
    for host in &hosts {
        enable_sync(host).await;
    }
    hosts
}

/// The workspace root under `tmp`, with its marker.
fn workspace_root(tmp: &tempfile::TempDir) -> PathBuf {
    let root = tmp.path().join("ws");
    std::fs::create_dir_all(root.join(format!(".{}", ctx().app_name))).unwrap();
    root.canonicalize().unwrap()
}

/// The sync node of `node_id`, on `net`, keeping its files under `tmp`.
fn node(net: &LoopbackNetwork, node_id: &str, tmp: &std::path::Path) -> Arc<Node> {
    let data = tmp.join("node");
    std::fs::create_dir_all(&data).unwrap();
    Arc::new(
        Node::new(ctx(), Arc::new(net.transport(node_id)), &data).with_hello_timing(HELLO_TIMING),
    )
}

/// Build (or rebuild) the processes of one host against `tmp`.
///
/// Everything on disk is left as it is: a host that restarts keeps its device record, its
/// ledger and its replica.
#[allow(clippy::too_many_arguments)] // One fixture, every knob a test turns.
async fn build(
    net: &LoopbackNetwork,
    node_id: &str,
    device_name: &str,
    priority: u8,
    embed: Option<Arc<dyn sapphire_framework_bridge::EmbedProvider>>,
    tmp: tempfile::TempDir,
    restarting: bool,
) -> Host {
    let ctx = ctx();
    let runtime_dir = tmp.path().join("run");
    std::fs::create_dir_all(&runtime_dir).unwrap();

    // This device's own record, in the workspace's ledger. Written before the server
    // starts, so its first Hello already carries the priority.
    let root = workspace_root(&tmp);
    let mut devices = Devices::open(&devices_dir(ctx, &root)).unwrap();
    if devices.by_node_id(node_id).is_none() {
        devices
            .add(device_name, Some(node_id.to_owned()), None)
            .unwrap();
    }
    devices.set_priority(device_name, priority).unwrap();

    let bridge_dir = BridgeDir::at(tmp.path().join("bridge")).unwrap();
    let control = Endpoint::in_dir("bridge", runtime_dir.clone());
    let bridge_runtime = start_bridge(&bridge_dir, &runtime_dir, embed.clone()).await;

    let endpoint = Endpoint::in_dir(ctx.app_name, runtime_dir.clone());
    // Each host its own selection: the hosts share this process's config directory.
    let selection = tmp.path().join("workspace.toml");
    let (runtime, mut server_task) = if restarting {
        // A runtime and a node of each build's own, as `p2p` makes them: the old ones must
        // be gone for the new ones to open the replica store and take the node id.
        let (endpoint, control, net, node_id, tmp_path) = (
            endpoint.clone(),
            control.clone(),
            net.clone(),
            node_id.to_owned(),
            tmp.path().to_owned(),
        );
        let build = move |_: &Settings| {
            AppServer::new(ctx, VERSION)
                .endpoint(endpoint.clone())
                .selection_file(selection.clone())
                .bridge_connector(BridgeConnector::at(control.clone(), "test", VERSION))
                .sync(sync_runtime(ctx, node(&net, &node_id, &tmp_path), &control))
        };
        (
            None,
            tokio::spawn(sapphire_framework_server::serve_restarting(ctx, (), build)),
        )
    } else {
        let runtime = sync_runtime(ctx, node(net, node_id, tmp.path()), &control);
        let server = AppServer::new(ctx, VERSION)
            .endpoint(endpoint.clone())
            .selection_file(selection)
            .bridge_connector(BridgeConnector::at(control.clone(), "test", VERSION))
            .sync(Arc::clone(&runtime));
        (
            Some(runtime),
            tokio::spawn(async move { server.run().await }),
        )
    };
    wait_until_listening(&endpoint, "the app server", &mut server_task).await;

    // The fixture's own connection to the bridge, for asking it directly.
    let (control_client, _) = connect_or_absent(
        &control,
        "bridge",
        ClientInfo {
            api: sapphire_bridge_api::API_VERSION,
            ..client_info("test")
        },
    )
    .await
    .unwrap()
    .expect("the bridge is listening");
    let bridge_client = Arc::new(BridgeClient::from_client(
        Arc::new(control_client),
        runtime_dir.clone(),
    ));

    let (client, _) = connect_or_absent(&endpoint, ctx.app_name, client_info("cli"))
        .await
        .unwrap()
        .expect("the app server is listening");
    // The host's one workspace, as a client selects it. On a restart the server has
    // already come back to it, and this is a no-op.
    let _: proto::CurrentWorkspace = client
        .call(
            proto::WORKSPACE_SELECT,
            proto::WorkspaceSelectParams { dir: root.clone() },
        )
        .await
        .expect("selecting the host's workspace");

    Host {
        tmp: Some(tmp),
        node_id: node_id.to_owned(),
        device_name: device_name.to_owned(),
        ws: root,
        runtime_dir,
        client,
        net: net.clone(),
        bridge_client,
        runtime,
        server: Some(server_task),
        bridge: Some(bridge_runtime),
        embed,
        restarting,
    }
}

/// A sync runtime over `node`, embedding through the bridge at `control`, with the test's
/// backfill timing.
fn sync_runtime(ctx: &'static AppContext, node: Arc<Node>, control: &Endpoint) -> Arc<SyncRuntime> {
    // Embedding asks this host's own bridge, not the process environment's.
    let runtime = Arc::new(SyncRuntime::new(ctx, node).with_bridge_endpoint(control.clone()));
    // A test cannot wait ten minutes: the primary fills in at once, and looks every second.
    runtime.set_backfill_timing(sapphire_framework_server::BackfillTiming {
        grace: Duration::ZERO,
        interval: Duration::from_secs(1),
    });
    runtime
}

impl Host {
    /// This host's node id on the loopback network.
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// The sync runtime, while the app server runs. `None` once stopped, and for a
    /// restarting host.
    pub fn runtime(&self) -> Option<Arc<SyncRuntime>> {
        self.runtime.clone()
    }

    /// This host's connection to its own bridge.
    pub fn bridge(&self) -> &BridgeClient {
        &self.bridge_client
    }

    /// The workspace's devices and roles, as this host's node sees them.
    pub async fn peers(&self) -> PeersResult {
        let ws = self.workspace_id().await;
        let answer: PeersResult = self
            .client
            .call(proto::SYNC_PEERS, serde_json::json!({}))
            .await
            .unwrap_or_else(|err| panic!("sync.peers on {}: {err}", self.node_id));
        debug_assert!(answer.roles.iter().all(|r| r.workspace_id == ws));
        answer
    }

    /// The id of this host's own device record.
    pub async fn device_id(&self) -> GrainId {
        Devices::open(&devices_dir(ctx(), &self.ws))
            .unwrap()
            .by_node_id(&self.node_id)
            .expect("this host's own record")
            .id
    }

    /// The shared workspace id, as `.<app>/sync-id` holds it.
    pub async fn workspace_id(&self) -> GrainId {
        std::fs::read_to_string(sync_id_path(self))
            .expect("the workspace has a sync-id")
            .trim()
            .parse()
            .expect("the sync-id is a grain-id")
    }

    /// Close this host's open sync sessions, as if its connections had been cut.
    pub async fn drop_connections(&self) {
        if let Some(runtime) = self.runtime() {
            runtime.drop_connections().await;
        }
    }

    /// Stop this host's app server and bridge, leaving every directory as it is.
    ///
    /// The app server is asked to exit rather than aborted: its shutdown path is what stops
    /// the watcher and closes the workspaces, and an aborted server would leave the watcher
    /// running and the replica store locked for the next start.
    pub async fn stop(&mut self) {
        let _: std::result::Result<proto::Ack, _> = self
            .client
            .call(sapphire_ipc::SHUTDOWN_METHOD, serde_json::json!({}))
            .await;
        if let Some(server) = self.server.take() {
            let _ = server.await;
        }
        // Dropping the runtime drops the replica, which drops the replica store: a redb
        // database is locked until then, and the restarted host must be able to open it.
        self.runtime = None;
        self.stop_bridge().await;
    }

    /// Bring this host back, against the same directories, with sync wired but not enabled.
    pub async fn restart(mut self, net: &LoopbackNetwork) -> Host {
        self.stop_bridge().await;
        let tmp = self
            .tmp
            .take()
            .expect("a host keeps its directories until it restarts");
        // Keep the priority already on disk rather than resetting it.
        let priority = Devices::open(&devices_dir(ctx(), &self.ws))
            .unwrap()
            .by_node_id(&self.node_id)
            .expect("a restarting host has its record")
            .priority;
        let embed = self.embed.take();
        build(
            net,
            &self.node_id,
            &self.device_name,
            priority,
            embed,
            tmp,
            self.restarting,
        )
        .await
    }

    /// Ask the app server to restart itself in place (`server.restart`, a host from
    /// [`start_host_restarting`]), wait until the old server has closed this host's
    /// connection, and connect to the new one.
    pub async fn restart_in_place(&mut self) {
        assert!(self.restarting, "only a restarting host restarts in place");
        let _: proto::Ack = self
            .client
            .call(proto::SERVER_RESTART, serde_json::json!({}))
            .await
            .expect("server.restart answers");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let answer: std::result::Result<serde_json::Value, _> = self
                .client
                .call(proto::SERVER_INFO, serde_json::json!({}))
                .await;
            if answer.is_err() {
                break;
            }
            assert!(Instant::now() < deadline, "the old app server kept serving");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let endpoint = Endpoint::in_dir(ctx().app_name, self.runtime_dir.clone());
        let (client, _) = connect_or_absent(&endpoint, ctx().app_name, client_info("cli"))
            .await
            .unwrap()
            .expect("the app server is listening again");
        self.client = client;
    }

    /// Stop this host's bridge, as if the daemon had died, and leave the app server running.
    async fn stop_bridge(&mut self) {
        if let Some(bridge) = self.bridge.take() {
            tear_down(bridge);
        }
        // The socket file outlives the process that made it. Waiting here is what lets the
        // restarted bridge reclaim it.
        wait_until_not_listening(&Endpoint::in_dir("bridge", self.runtime_dir.clone())).await;
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // A test ends here, inside an async context, so the teardown goes to a thread of its
        // own — see [`tear_down`].
        if let Some(bridge) = self.bridge.take() {
            std::thread::spawn(move || drop(bridge));
        }
    }
}

/// Make two hosts share one workspace, each in the other's ledger.
///
/// The two halves of "these hosts share a workspace": the ledger, so each node knows the
/// other device, and the `sync-id`, so both servers agree which workspace it is. In the field
/// both arrive by pairing (`workspace join`); a test says so directly.
pub fn introduce(a: &Host, b: &Host) {
    introduce_all(&[a, b]);
}

/// Introduce every pair of `hosts`: one shared workspace identity and full ledgers.
pub fn introduce_all(hosts: &[&Host]) {
    let shared = GrainId::random();
    for host in hosts {
        std::fs::write(sync_id_path(host), format!("{shared}\n")).unwrap();
    }
    for from in hosts {
        for to in hosts {
            if !std::ptr::eq(*from, *to) {
                copy_device(from, to);
            }
        }
    }
}

/// `<root>/.<app>/sync-id`.
fn sync_id_path(host: &Host) -> PathBuf {
    host.ws.join(format!(".{}", ctx().app_name)).join("sync-id")
}

/// Give `to` the record of `from`'s own device, byte for byte: the ledger is synced, so a
/// device travels to another host as the same file.
fn copy_device(from: &Host, to: &Host) {
    let own = Devices::open(&devices_dir(ctx(), &from.ws))
        .unwrap()
        .by_node_id(&from.node_id)
        .unwrap()
        .clone();
    Devices::write_record(&devices_dir(ctx(), &to.ws), &own).unwrap();
}

/// What a client says it is. The version must match the server's, or the handshake replaces
/// what it finds.
fn client_info(kind: &str) -> ClientInfo {
    ClientInfo {
        kind: kind.to_owned(),
        version: VERSION.to_owned(),
        api: sapphire_backend::protocol::API_VERSION,
        app_api: None,
        pid: std::process::id(),
    }
}

/// Start a host's bridge on a runtime of its own — see [`Host`]'s `bridge` for why — and
/// wait until it listens. It has no workgroup and a network of its own: it serves embedding
/// and the relayed pages, not sync.
async fn start_bridge(
    bridge_dir: &BridgeDir,
    runtime_dir: &std::path::Path,
    embed: Option<Arc<dyn sapphire_framework_bridge::EmbedProvider>>,
) -> tokio::runtime::Runtime {
    let control = Endpoint::in_dir("bridge", runtime_dir.to_path_buf());
    let data = Endpoint::in_dir("bridge-data", runtime_dir.to_path_buf());
    let alone = LoopbackNetwork::new();
    let build = {
        let bridge_dir = bridge_dir.clone();
        let control = control.clone();
        move || {
            let bridge = Bridge::new(
                bridge_dir.clone(),
                Arc::new(alone.transport("bridge")),
                VERSION,
            )
            .map(|bridge| {
                let bridge = bridge
                    .net(NetConfig {
                        wake_on_sync: false,
                        discovery: false,
                        relays: Vec::new(),
                        use_default_relays: false,
                    })
                    .control_endpoint(control.clone())
                    .data_endpoint(data.clone());
                match &embed {
                    Some(provider) => bridge.embed_provider(Arc::clone(provider)),
                    None => bridge,
                }
            });
            std::future::ready(bridge)
        }
    };
    let bridge_runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime for the bridge");
    let mut bridge_task = bridge_runtime.spawn(serve_restarting(build));
    wait_until_listening(&control, "the bridge", &mut bridge_task).await;
    bridge_runtime
}

/// Drop a bridge's runtime on a thread of its own: dropping a multi-threaded runtime is
/// blocking work, which tokio refuses on an async worker.
fn tear_down(runtime: tokio::runtime::Runtime) {
    std::thread::spawn(move || drop(runtime))
        .join()
        .expect("the bridge's runtime is torn down");
}

/// Wait until nothing answers on `endpoint` any more, polling rather than sleeping.
async fn wait_until_not_listening(endpoint: &Endpoint) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while sapphire_ipc::probe(endpoint).await.unwrap_or(false) {
        assert!(
            Instant::now() < deadline,
            "the bridge kept listening after it was stopped"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Wait until `task` listens on `endpoint`, polling rather than sleeping.
///
/// A task that stopped instead fails the wait with its own result, so a startup error is
/// reported as itself rather than as a timeout.
async fn wait_until_listening<T: std::fmt::Debug>(
    endpoint: &Endpoint,
    what: &str,
    task: &mut tokio::task::JoinHandle<T>,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !sapphire_ipc::probe(endpoint).await.unwrap_or(false) {
        if task.is_finished() {
            panic!("{what} stopped before it listened: {:?}", task.await);
        }
        assert!(Instant::now() < deadline, "{what} never started listening");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ── live-propagation fixtures ───────────────────────────────────────────────

/// Enable sync on `host`'s workspace, the way a client would.
pub async fn enable_sync(host: &Host) {
    let _: proto::SyncEnableResult = host
        .client
        .call(proto::SYNC_ENABLE, serde_json::json!({}))
        .await
        .unwrap();
}

/// [`enable_sync`] for a host that has just come back through [`Host::restart`].
///
/// The previous app server's session tasks can still be winding down on this test's
/// runtime, holding the replica store's redb lock for a moment longer — a real process exit
/// would release it at once (#141). A failed open leaves nothing behind, so "Database
/// already open" is waited out against a deadline; any other error fails at once.
///
/// Only for restarts: on a first open the same error would be a regression of the
/// first-open race the app server guards against, and must fail the test.
pub async fn enable_sync_after_restart(host: &Host) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let answer: std::result::Result<proto::SyncEnableResult, _> = host
            .client
            .call(proto::SYNC_ENABLE, serde_json::json!({}))
            .await;
        match answer {
            Ok(_) => return,
            Err(err)
                if format!("{err:?}").contains("Database already open")
                    && Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(err) => panic!("sync.enable failed: {err:?}"),
        }
    }
}

/// Two hosts sharing one workspace, synced and introduced.
pub async fn synced_pair(net: &LoopbackNetwork) -> (Host, Host) {
    let a = start_host(net, NODE_A, "host-a").await;
    let b = start_host(net, NODE_B, "host-b").await;
    introduce(&a, &b);
    enable_sync(&a).await;
    enable_sync(&b).await;
    (a, b)
}

/// Three hosts sharing one workspace: `a`, a middle host `s`, and `b`.
pub async fn synced_triple(net: &LoopbackNetwork) -> (Host, Host, Host) {
    let a = start_host(net, NODE_A, "host-a").await;
    let s = start_host(net, NODE_S, "host-s").await;
    let b = start_host(net, NODE_B, "host-b").await;
    introduce_all(&[&a, &s, &b]);
    enable_sync(&a).await;
    enable_sync(&s).await;
    enable_sync(&b).await;
    (a, s, b)
}

/// Wait until every host holds an open live session to every peer its node reports as
/// connected.
///
/// "Settled" is about the dialer, not the files: the initial exchange of each session is
/// what catches a host up, and `open_live_session` returns only once both sides have said
/// `Done` and `Settled`. An open session to a peer therefore means "caught up with that
/// peer", which is the state the live-propagation tests need before they write anything.
///
/// Unreachable peers are excluded by the node's own `connected` report — the loopback
/// answers it from the partition's edges, so a host nobody can reach never blocks this.
pub async fn settle(hosts: &[&Host]) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let mut settled = true;
        for host in hosts {
            let Some(runtime) = host.runtime() else {
                settled = false;
                break;
            };
            let peers = host.peers().await;
            let connected: HashSet<GrainId> = peers
                .peers
                .iter()
                .filter(|p| p.connected && p.node_id != host.node_id())
                .map(|p| p.device_id)
                .collect();
            let open: HashSet<GrainId> = runtime
                .live_session_devices(&host.ws)
                .await
                .into_iter()
                .collect();
            if !connected.is_subset(&open) {
                eprintln!(
                    "NOT SETTLED on {}: connected={:?} open={:?}",
                    host.node_id(),
                    connected,
                    open
                );
                settled = false;
                break;
            }
        }
        if settled {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the hosts never settled into live sessions"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Wait until every host's node reports `want` as the primary device of its workspace.
pub async fn await_primary(hosts: &[&Host], want: GrainId) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let mut all = true;
        for host in hosts {
            let peers = host.peers().await;
            let ws = host.workspace_id().await;
            if peers.roles_for(ws).and_then(|r| r.primary) != Some(want) {
                all = false;
            }
        }
        if all {
            return;
        }
        if Instant::now() >= deadline {
            for host in hosts {
                eprintln!("peers of {}: {:?}", host.node_id(), host.peers().await);
            }
            panic!("the hosts never agreed on {want}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// How many writes this host has made onto loopback streams — the test's stand-in for
/// frames sent.
pub fn frames_sent(host: &Host) -> u64 {
    host.net.frames_sent(host.node_id())
}

/// Wait until every listed host has gone `quiet_for` without writing onto a loopback
/// stream, and return each one's counter as it was during that window — a stable baseline
/// to compare later counters against.
///
/// This is [`settle`]'s idea applied to silence: poll with a deadline instead of sleeping a
/// fixed span and trusting it. "Has this host stopped talking" is a claim about the storm
/// rules, but the fixed-sleep-then-compare form of it was also a claim about the machine —
/// the counter counts buffer writes ([`LoopbackNetwork::frames_sent`]), and on a loaded CI
/// runner a write belonging to an earlier round can land inside the window and read as a
/// loop. Waiting *for* quiet makes the window start when the talking stops, so stragglers
/// delay the measurement rather than corrupt it.
///
/// Panics once `deadline` passes without the counters holding still, which is what a real
/// loop looks like: a host that never stops.
pub async fn quiet(hosts: &[&Host], quiet_for: Duration, deadline: Duration) -> Vec<u64> {
    let deadline = Instant::now() + deadline;
    let mut last: Vec<u64> = hosts.iter().map(|host| frames_sent(host)).collect();
    let mut unchanged_since = Instant::now();
    loop {
        assert!(
            Instant::now() < deadline,
            "the hosts never went quiet: their counters sat at {last:?} while writes kept arriving"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        let current: Vec<u64> = hosts.iter().map(|host| frames_sent(host)).collect();
        if current != last {
            last = current;
            unchanged_since = Instant::now();
            continue;
        }
        if unchanged_since.elapsed() >= quiet_for {
            return last;
        }
    }
}
