//! Two complete sapphire-sync hosts, built from the real pieces.
//!
//! A *host* is an app server, its sync node and a workspace — everything a machine runs,
//! and nothing a machine does not. Two of them on one [`LoopbackNetwork`] are the whole
//! architecture in miniature: client → app server → its node → peer node → peer app
//! server → files, which is what the scenario tests exercise. The harness models the
//! framework's own `sapphire-framework-server/tests/common/mod.rs` — the same structure
//! and the same polling discipline (deadlines and conditions, never a blind sleep) —
//! but with this application's pieces: sapphire-sync's own [`CTX`], the app's marker
//! name, and the wiring `sapphire_sync_server::build_serve` builds for one host, twice.
//!
//! Everything is in this process rather than spawned. A spawned app server finds its
//! socket through `SAPPHIRE_RUNTIME_DIR`, and that is one variable in one environment:
//! two hosts cannot hold two values of it. So the harness constructs everything
//! explicitly, one app server per host, each against its own runtime
//! directory (`host-<name>/run`) — which is what separates the hosts' IPC endpoints on
//! both carriers: on Unix the endpoint's directory *is* the socket path; on Windows the
//! pipe name is salted with a hash of the directory (framework PR #152), so same-named
//! endpoints in different directories get distinct pipes.
//!
//! Every test file is its own crate, so a fixture one of them does not use is reported
//! as dead code.
#![allow(dead_code)]

/// Emitted once per scenario run, on failure only, ahead of the panic message.
pub fn init_tracing() {
    use tracing_subscriber::fmt::format::FmtSpan;
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_span_events(FmtSpan::NONE)
        .try_init();
}

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use grain_id::GrainId;
pub use sapphire_framework_net::peer::LoopbackNetwork;
use sapphire_registry::Devices;
use sapphire_sync_core::CTX;
use sapphire_sync_core::framework::backend::protocol as proto;
use sapphire_sync_core::framework::ipc::{Client, ClientInfo, Endpoint, connect_or_absent, probe};
use sapphire_sync_core::framework::server::sync::node::devices_dir;
use sapphire_sync_core::framework::server::{AppServer, Node, SyncRuntime};
use sapphire_sync_core::framework::workspace::AppContext;

/// The node id of the first host: 64 lowercase hex digits, as the ledger wants them.
pub const NODE_A: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
/// The node id of the second host.
pub const NODE_B: &str = "b1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

/// The version every side reports, so a client and a server always agree.
pub const VERSION: &str = "0.0.0";

/// This application's context, the same `static` the app's binaries use.
///
/// Its directories are pointed into a scratch tree once per test binary, before any
/// workspace is opened (first writer wins), and the one tree serves every host.
///
/// Sharing one tree is safe, and recording *why* is the point: two verified findings
/// the later tasks rely on.
///
/// - A workspace's cache is `<cache>/<uuid>/`, and the uuid is derived from the
///   *canonicalized root path* (`AppContext::cache_dir_for` → workspace `path_uuid`),
///   so no two workspaces — on one host or on two — land on the same cache directory.
///   The hosts' roots here differ (`host-a/notes` vs `host-b/notes`), so their canonical
///   paths and uuids differ; the same keying applies to the data and config categories.
/// - The sync *identity* is deliberately not path-derived: it is the `sync-id` grain-id
///   inside the workspace's marker directory (`.<app>/sync-id`, `sync/id.rs`), the same
///   bytes on every device. The registry `config.toml` entry is the CLI's local list,
///   not the sync identity — sync needs no registry entry (see [`introduce`]).
pub fn ctx() -> &'static AppContext {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| tempfile::tempdir().expect("a scratch tree"));
    // Idempotent: only the first call takes effect, and every call passes the same paths.
    CTX.set_cache_dir(dir.path().join("cache"));
    CTX.set_data_dir(dir.path().join("data"));
    CTX.set_config_dir(dir.path().join("config"));
    &CTX
}

/// One machine: its app server, its sync node and its workspace.
pub struct Host {
    /// Kept for the host's whole life; the temp directory is removed on drop.
    tmp: Option<tempfile::TempDir>,
    /// This host's node id on the loopback network.
    node_id: String,
    /// The workspace root: the one this host's server serves.
    pub ws: PathBuf,
    /// Where this host's sockets live.
    runtime_dir: PathBuf,
    /// This host's connection to its own app server: the "client" end of the picture.
    pub client: Client,
    /// The sync runtime, held so teardown drops it and releases the replica store.
    runtime: Option<Arc<SyncRuntime>>,
    server: Option<tokio::task::JoinHandle<sapphire_sync_core::framework::server::Result<()>>>,
}

/// A fresh host with an app server of its own, sync wired but not enabled.
pub async fn start_host(net: &LoopbackNetwork, node_id: &str, device_name: &str) -> Host {
    let tmp = tempfile::tempdir().expect("a host tree");
    let ctx = ctx();
    let runtime_dir = tmp.path().join("run");
    std::fs::create_dir_all(&runtime_dir).unwrap();

    // The workspace root with its marker directory: the shape
    // `Workspace::from_root` accepts.
    let root = tmp.path().join("notes");
    std::fs::create_dir_all(root.join(format!(".{}", ctx.app_name))).unwrap();
    let root = root.canonicalize().unwrap();

    // This device's record in the workspace's ledger; [`introduce`] copies it to the other
    // host's, the state a real pairing leaves.
    Devices::open(&devices_dir(ctx, &root))
        .unwrap()
        .add(device_name, Some(node_id.to_owned()), None)
        .unwrap();

    // The app server, with sync on a node of its own, as `build_serve`'s `p2p` wires it but
    // on the loopback network.
    let data = tmp.path().join("node");
    std::fs::create_dir_all(&data).unwrap();
    let node = Node::new(ctx, Arc::new(net.transport(node_id)), &data);
    let runtime = Arc::new(SyncRuntime::new(ctx, Arc::new(node)));
    let endpoint = Endpoint::in_dir(ctx.app_name, runtime_dir.clone());
    // Both hosts share the process's `CTX`, so each keeps its selected workspace in a
    // file of its own rather than the shared config directory.
    let server = AppServer::new(ctx, VERSION)
        .app_api(sapphire_sync_api::API_VERSION)
        .endpoint(endpoint.clone())
        .selection_file(tmp.path().join("workspace.toml"))
        .sync(Arc::clone(&runtime));
    let server_task = tokio::spawn(async move { server.run().await });
    wait_until_listening(&endpoint, "the app server").await;

    let (client, _) = connect_or_absent(&endpoint, ctx.app_name, client_info("cli"))
        .await
        .unwrap()
        .expect("the app server is listening");
    // A server serves one workspace, and comes up with none: select this host's.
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
        ws: root,
        runtime_dir,
        client,
        runtime: Some(runtime),
        server: Some(server_task),
    }
}

/// This host's node id on the loopback network.
impl Host {
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// The sync runtime, while the app server runs.
    pub fn runtime(&self) -> Option<Arc<SyncRuntime>> {
        self.runtime.clone()
    }
}

/// Enable sync on both hosts for one workspace, and make them able to reach each other.
///
/// The two halves of "these hosts share a workspace": the ledger, so each node knows
/// the other device, and the `sync-id`, so both servers agree which workspace it is. In
/// the field both arrive by pairing and by the workspace itself being synced; a test has
/// to say so. The sync-id here is the *whole* identity: the registry `config.toml` entry
/// is not consulted by the server at all — the identity is this file, which is why a
/// workspace freshly cloned to another machine syncs without any registry setup.
pub fn introduce(a: &Host, b: &Host) {
    // A workspace's identity is a grain-id in `.<app>/sync-id`, and it travels with the
    // workspace. Minting one per host would make two unrelated workspaces that never
    // merge.
    let shared = GrainId::random();
    for host in [a, b] {
        std::fs::write(sync_id_path(host), format!("{shared}\n")).unwrap();
    }
    copy_device(a, b);
    copy_device(b, a);
}

/// `<root>/.<app>/sync-id`.
fn sync_id_path(host: &Host) -> PathBuf {
    host.ws.join(format!(".{}", ctx().app_name)).join("sync-id")
}

/// Give `to` the record of `from`'s own device, byte for byte: the ledger is synced, so a
/// device travels to another host as the same file, with its id intact.
fn copy_device(from: &Host, to: &Host) {
    let own = Devices::open(&devices_dir(ctx(), &from.ws))
        .unwrap()
        .by_node_id(from.node_id())
        .unwrap()
        .clone();
    Devices::write_record(&devices_dir(ctx(), &to.ws), &own).unwrap();
}

/// What a client of the app server says it is. The API version must match the
/// server's, or the handshake fails; the crate version is only reported.
fn client_info(kind: &str) -> ClientInfo {
    ClientInfo {
        kind: kind.to_owned(),
        version: VERSION.to_owned(),
        api: proto::API_VERSION,
        app_api: None,
        pid: std::process::id(),
    }
}

/// Wait until something listens on `endpoint`, polling rather than sleeping.
pub async fn wait_until_listening(endpoint: &Endpoint, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !probe(endpoint).await.unwrap_or(false) {
        assert!(Instant::now() < deadline, "{what} never started listening");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The default deadline for a [`poll_until`] wait, in seconds.
pub const POLL_TIMEOUT_SECS: u64 = 10;

/// Poll `condition` until it holds or the deadline passes.
///
/// The framework harness's discipline, in one helper: every wait names the condition it
/// waits for, and a missed condition is a *deadline*, not a sleep. Never call
/// `std::thread::sleep` in a scenario to "give it time" — a slow machine turns that
/// into a flake, a fast one into dead time.
///
/// On a missed deadline the panic says how far the wait got, not only that it ran out:
/// how long it polled, how many times, and what each host's node reported about its
/// peers. A bare "never converged" leaves the reader to re-run the scenario to learn
/// whether the pair was ever connected at all (#483).
pub async fn poll_until<F, T>(condition: F, what: &str) -> T
where
    F: FnMut() -> Option<T>,
{
    poll_until_with(condition, what, Duration::from_secs(POLL_TIMEOUT_SECS)).await
}

/// [`poll_until`] with an explicit deadline, for waits that are known to be slower than
/// the default — a propagation over a real loopback pair on a loaded runner, say.
///
/// The deadline is per-wait on purpose: one global constant tuned for the fastest
/// condition in the suite is too short for the slowest one, and raising it for all of
/// them would only make genuine regressions take longer to report.
pub async fn poll_until_with<F, T>(condition: F, what: &str, timeout: Duration) -> T
where
    F: FnMut() -> Option<T>,
{
    poll_until_with_extra(condition, what, timeout, String::new()).await
}

/// [`poll_until_with`] with extra text appended to a missed deadline's message.
///
/// The polling loop lives here and nowhere else — every other wait in this harness is
/// this function with a different deadline or a different piece of trailing text, so
/// the interval and the message shape cannot drift between them.
pub async fn poll_until_with_extra<F, T>(
    mut condition: F,
    what: &str,
    timeout: Duration,
    extra: String,
) -> T
where
    F: FnMut() -> Option<T>,
{
    poll_until_with_extra_async(
        move || std::future::ready(condition()),
        what,
        timeout,
        extra,
    )
    .await
}

/// [`poll_until_with_extra`] for a condition that has to be awaited.
///
/// This is the one loop. Every other wait in this harness reaches it, so the deadline,
/// the poll interval and the message shape exist once and cannot drift.
pub async fn poll_until_with_extra_async<F, Fut, T>(
    mut condition: F,
    what: &str,
    timeout: Duration,
    extra: String,
) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = Instant::now() + timeout;
    let mut polls: u64 = 0;
    loop {
        if let Some(value) = condition().await {
            return value;
        }
        polls += 1;
        if Instant::now() >= deadline {
            panic!(
                "never converged: {what} (gave up after {} polls over {:.1}s){}",
                polls,
                timeout.as_secs_f64(),
                if extra.is_empty() {
                    String::new()
                } else {
                    format!("\n{extra}")
                }
            );
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Wait until every host holds an open live session to every peer its node reports as
/// connected.
///
/// "Settled" is about the dialer, not the files: the initial exchange of each session is
/// what catches a host up, and a session opens only once both sides have said `Done` and
/// `Settled`. An open session to a peer therefore means "caught up with that peer" — the
/// state the scenario needs before it writes anything, so the writes below are carried
/// live and the polls that follow measure exactly one propagation, not a catch-up.
pub async fn settle(hosts: &[&Host]) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let mut settled = true;
        for host in hosts {
            let Some(runtime) = host.runtime() else {
                settled = false;
                break;
            };
            let peers: proto::PeersResult = host
                .client
                .call(proto::SYNC_PEERS, serde_json::json!({}))
                .await
                .expect("the server answers sync.peers");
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

/// Enable sync on `host`'s workspace, the way a client would.
///
/// `enable` dials immediately ("dial now so enabling converges"), so a workspace enabled
/// on a host whose peer is already running starts its first session without waiting for
/// the dial loop.
pub async fn enable_sync(host: &Host) {
    let _: proto::SyncEnableResult = host
        .client
        .call(proto::SYNC_ENABLE, serde_json::json!({}))
        .await
        .unwrap();
}

/// Two hosts sharing one workspace, synced, introduced and settled.
///
/// Each host founds its own ledger; [`introduce`] then gives each host a copy of the
/// other's device record (so each node lets the other in) and the same
/// `sync-id` (the workspace identity both servers key on). Both then enable sync, which
/// dials immediately. The returned pair has open live sessions; the caller can write
/// from either side.
pub async fn synced_pair(net: &LoopbackNetwork) -> (Host, Host) {
    let a = start_host(net, NODE_A, "host-a").await;
    let b = start_host(net, NODE_B, "host-b").await;
    introduce(&a, &b);
    tokio::time::timeout(Duration::from_secs(20), enable_sync(&a))
        .await
        .expect("enable_sync(a) timed out (20s)");
    tokio::time::timeout(Duration::from_secs(20), enable_sync(&b))
        .await
        .expect("enable_sync(b) timed out (20s)");
    tokio::time::timeout(Duration::from_secs(45), settle(&[&a, &b]))
        .await
        .expect("the hosts never settled (45s timeout)");
    (a, b)
}

/// Write a file into `host`'s workspace, creating parent directories.
///
/// This is an edit made *outside* the server — as if the user had saved from an editor —
/// which is the case the watcher exists for. The scenario then waits for the change to
/// propagate; it never touches the other host's tree directly.
pub fn write(host: &Host, rel: &str, content: &str) {
    let path = host.ws.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

/// Assert the two hosts' workspaces hold exactly the same file tree, file by file.
///
/// The final assertion of the scenario: after the last convergence poll, both roots must
/// agree on every relative path and every file's bytes — the marker directories excluded,
/// since each side's sync state (its replica store, its staging) is deliberately local.
///
/// On Windows the canonical roots spell with `\?\` prefixes; a path printed into the
/// panic message would be noisy but the comparison itself is over relative paths, which
/// spell identically.
pub fn assert_roots_match(a: &Host, b: &Host) {
    let files_of = |root: &Path| -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for entry in walk(root) {
            let rel = entry
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = std::fs::read(&entry).unwrap();
            out.push((rel, bytes));
        }
        out.sort_by(|x, y| x.0.cmp(&y.0));
        out
    };
    let left = files_of(&a.ws);
    let right = files_of(&b.ws);
    assert_eq!(
        left.iter().map(|(rel, _)| rel).collect::<Vec<_>>(),
        right.iter().map(|(rel, _)| rel).collect::<Vec<_>>(),
        "the two roots list different files"
    );
    for ((rel, left_bytes), (_, right_bytes)) in left.iter().zip(right.iter()) {
        assert_eq!(left_bytes, right_bytes, "{rel} differs between the hosts");
    }
}

/// Every file under `root`, recursively, skipping the app's marker directory.
///
/// Shared by the harness (`assert_roots_match`) and by `conflict.rs`, which names the
/// files in a directory rather than the files it wrote.
pub fn walk(root: &Path) -> Vec<std::path::PathBuf> {
    let marker = format!(".{}", ctx().app_name);
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                if path
                    .file_name()
                    .map(|n| n != std::ffi::OsStr::new(&marker))
                    .unwrap_or(true)
                {
                    stack.push(path);
                }
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// [`poll_until`] for a condition that has to be awaited.
///
/// A few conditions are only reachable through an `async` call — the runtime's own
/// [`SyncRuntime::status`], say, which awaits the workspace table. The
/// polling discipline is the same: name the condition, and let a missed one be a
/// deadline rather than a blind sleep.
pub async fn poll_until_async<F, Fut, T>(condition: F, what: &str) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    poll_until_with_extra_async(
        condition,
        what,
        Duration::from_secs(POLL_TIMEOUT_SECS),
        String::new(),
    )
    .await
}

/// The text of `host`'s `<rel>` file, or `None` while it does not exist yet.
pub fn read_text(host: &Host, rel: &str) -> Option<String> {
    std::fs::read_to_string(host.ws.join(rel)).ok()
}

/// One `sync.peers` call, so [`peer_report`] can bound it. An error is reported, not
/// propagated: a diagnostic that fails must not become the failure.
async fn peer_call(host: &Host) -> std::result::Result<proto::PeersResult, String> {
    host.client
        .call(proto::SYNC_PEERS, serde_json::json!({}))
        .await
        .map_err(|e| e.to_string())
}

/// What each host's node says about its peers, as one line per host.
///
/// Emitted into a failed propagation wait's panic message. It answers the question the
/// bare deadline could not: was the pair connected at all when the wait gave up, or did
/// it never get that far? A host with no connected peer points at pairing or dialling;
/// a host with a connected peer points at propagation itself.
pub async fn peer_report(hosts: &[&Host]) -> String {
    let mut out = String::new();
    for host in hosts {
        // Bounded, like every other wait here: a diagnostic must not be the thing that
        // hangs. `Client::call` has no deadline of its own, so a stuck server handler —
        // itself a plausible state after a propagation flake — would otherwise turn a
        // clean 30s failure into an unbounded one.
        let peers: proto::PeersResult =
            match tokio::time::timeout(Duration::from_secs(5), peer_call(host)).await {
                Err(_) => {
                    out.push_str(&format!(
                        "  {}: sync.peers timed out after 5s\n",
                        host.node_id()
                    ));
                    continue;
                }
                Ok(Ok(peers)) => peers,
                Ok(Err(e)) => {
                    out.push_str(&format!("  {}: sync.peers failed: {e}\n", host.node_id()));
                    continue;
                }
            };
        let others: Vec<String> = peers
            .peers
            .iter()
            .filter(|p| p.node_id != host.node_id())
            .map(|p| format!("{}(connected={})", p.name, p.connected))
            .collect();
        let live: Vec<String> = match host.runtime() {
            Some(r) => r
                .live_session_devices(&host.ws)
                .await
                .into_iter()
                .map(|d| d.to_string())
                .collect(),
            None => Vec::new(),
        };
        out.push_str(&format!(
            "  {}: peers=[{}] live_sessions=[{}]\n",
            host.node_id(),
            if others.is_empty() {
                "(none)".to_owned()
            } else {
                others.join(", ")
            },
            if live.is_empty() {
                "(none)".to_owned()
            } else {
                live.join(", ")
            },
        ));
    }
    out
}

/// [`poll_until_with`] whose panic message also carries [`peer_report`] for `hosts`.
///
/// Use this for waits where the interesting question on failure is *why* the propagation
/// stopped, not merely that it did.
pub async fn poll_until_with_peers<F, T>(
    mut condition: F,
    what: &str,
    timeout: Duration,
    hosts: &[&Host],
) -> T
where
    F: FnMut() -> Option<T>,
{
    // Two snapshots, because the question on failure is both "was the pair ever
    // connected" and "what did the wait leave behind". A pre-wait report alone reads
    // `connected=true` for a settled pair no matter what broke — which is exactly the
    // state of the converted call site, where `synced_pair` has already settled the
    // pair — so on its own it cannot tell "never connected" from "connected but the
    // edit never arrived".
    let before = peer_report(hosts).await;
    let owned: Vec<&Host> = hosts.to_vec();

    // The deadline is checked here rather than left to the shared loop, so the
    // post-wait snapshot can be taken after it has actually passed. Same interval,
    // same message shape, same single place for the timeout.
    let deadline = Instant::now() + timeout;
    let mut polls: u64 = 0;
    loop {
        if let Some(value) = condition() {
            return value;
        }
        polls += 1;
        if Instant::now() >= deadline {
            let after = peer_report(&owned).await;
            std::panic::panic_any(format!(
                "never converged: {what} (gave up after {polls} polls over {:.1}s)\n\
                 --- before the wait ---\n{before}\
                 --- after the deadline ---\n{after}",
                timeout.as_secs_f64()
            ));
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
