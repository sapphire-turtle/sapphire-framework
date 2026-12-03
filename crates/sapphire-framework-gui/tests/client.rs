use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sapphire_bridge_api::settings::EntryValue;
use sapphire_bridge_api::{ConfigEntry, Entry, Scope, Value};
use sapphire_framework_gui::client::*;
use sapphire_framework_server::sync::testing::lone_runtime;
use sapphire_framework_server::{AppServer, Settings};
use sapphire_ipc::Endpoint;
use sapphire_workspace::{AppContext, AppKind};

static CTX: AppContext = AppContext::new("sapphire-guitest");
const APP: AppIdentity = AppIdentity {
    app_name: "sapphire-guitest",
    version: "0.0.0",
};

/// Serialises the env vars `CTX` reads; one test at a time owns them.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Fixture {
    tmp: tempfile::TempDir,
    _env: std::sync::MutexGuard<'static, ()>,
    endpoints: Endpoints,
}

fn fixture() -> Fixture {
    let env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    for (var, cat) in [("CACHE", "cache"), ("DATA", "data"), ("CONFIG", "config")] {
        // SAFETY: serialised by `ENV` for every test in this binary.
        unsafe { std::env::set_var(format!("SAPPHIRE_GUITEST_{var}_DIR"), tmp.path().join(cat)) };
    }
    CTX.init(AppKind::Server);
    // `CTX`'s directories are the first test's for the whole binary: a workspace an earlier
    // test selected would still be selected.
    let selection = CTX
        .config_dir()
        .join(sapphire_framework_server::SELECTION_FILE);
    if let Err(e) = std::fs::remove_file(&selection) {
        assert_eq!(e.kind(), std::io::ErrorKind::NotFound, "{e}");
    }
    let run = tmp.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    let endpoints = Endpoints {
        app: Endpoint::in_dir(APP.app_name, run),
    };
    Fixture {
        tmp,
        _env: env,
        endpoints,
    }
}

fn config(f: &Fixture) -> ClientConfig {
    ClientConfig {
        app: APP,
        endpoints: f.endpoints.clone(),
        service_exes: ServiceExes {
            app: PathBuf::from("/nope/app"),
        },
        refresh: Duration::from_millis(100),
        fetch_timeout: Duration::from_secs(5),
        command_timeout: Duration::from_secs(30),
        install_timeout: Duration::from_secs(300),
    }
}

/// A sync-mounted app server on the fixture's endpoint, its node alone on its network.
async fn start_server(f: &Fixture) -> tokio::task::JoinHandle<()> {
    let runtime = lone_runtime(&CTX, &f.tmp.path().join("node"));
    let server = AppServer::new(&CTX, "0.0.0")
        .endpoint(f.endpoints.app.clone())
        .signals(false)
        .sync(runtime);
    let task = tokio::spawn(async move {
        let _ = server.run().await;
    });
    wait(|| async { sapphire_ipc::probe(&f.endpoints.app).await.unwrap() }).await;
    task
}

/// Stops the server the way its process does, over its own endpoint. Aborting the task would
/// leave its connections' tasks serving, and on Windows their pipe instances keep the name, so
/// neither the client nor a second server could tell it went.
async fn stop_server(f: &Fixture, task: tokio::task::JoinHandle<()>) {
    let info = sapphire_ipc::ClientInfo {
        kind: "test".into(),
        version: "0.0.0".into(),
        api: sapphire_backend::protocol::API_VERSION,
        app_api: None,
        pid: std::process::id(),
    };
    let (conn, _) = sapphire_ipc::connect_or_absent(&f.endpoints.app, APP.app_name, info)
        .await
        .unwrap()
        .expect("the server is listening");
    let _: serde_json::Value = conn
        .call(sapphire_ipc::SHUTDOWN_METHOD, serde_json::json!({}))
        .await
        .unwrap();
    drop(conn);
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .expect("the server must stop")
        .unwrap();
}

async fn wait<F, Fut>(mut check: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check().await {
        assert!(Instant::now() < deadline, "condition never held");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn outcome(client: &FrameworkClient, id: CommandId) -> Result<CommandOutput, CommandError> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(o) = client.drain_outcomes().into_iter().find(|o| o.id == id) {
            return o.result;
        }
        assert!(Instant::now() < deadline, "no outcome for {id:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn spawn(f: &Fixture) -> FrameworkClient {
    FrameworkClient::spawn(
        &tokio::runtime::Handle::current(),
        config(f),
        Arc::new(|| {}),
    )
}

/// The server's current workspace, as the snapshot has it.
fn current(client: &FrameworkClient) -> Option<sapphire_backend::protocol::CurrentWorkspace> {
    client
        .snapshot()
        .server
        .up()
        .and_then(|s| s.current.clone())
}

/// Make `<tmp>/<name>` the server's workspace, synced when `sync` says so.
async fn init(f: &Fixture, client: &FrameworkClient, name: &str, sync: bool) -> PathBuf {
    let dir = f.tmp.path().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let id = client.send(Command::WorkspaceInit {
        dir: dir.clone(),
        sync,
    });
    outcome(client, id).await.unwrap();
    wait(|| async {
        current(client).is_some_and(|w| w.root.ends_with(name) && w.sync.enabled == sync)
    })
    .await;
    current(client).unwrap().root
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_running_reads_absent_twice() {
    let f = fixture();
    let client = spawn(&f);
    wait(|| async { client.snapshot().fetched }).await;
    let s = (*client.snapshot()).clone();
    assert!(matches!(s.server, Conn::Absent));
    let id = client.send(Command::SyncEnable);
    let err = outcome(&client, id).await.unwrap_err();
    assert!(err.message.contains("not running"), "{err:?}");
    let id = client.send(Command::DeviceInvite {
        name: "laptop".into(),
        ttl_secs: None,
    });
    let err = outcome(&client, id).await.unwrap_err();
    assert!(err.message.contains("server is not running"), "{err:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_stops_reads_absent_and_one_that_returns_reads_up() {
    let f = fixture();
    let server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;
    stop_server(&f, server).await;
    wait(|| async { client.snapshot().server.up().is_none() }).await;
    let _server = start_server(&f).await;
    wait(|| async { client.snapshot().server.up().is_some() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_devices_page_reads_the_ledger_and_invites() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    // Nothing to invite into before the workspace syncs.
    init(&f, &client, "plain", false).await;
    let id = client.send(Command::DeviceInvite {
        name: "laptop".into(),
        ttl_secs: None,
    });
    assert!(outcome(&client, id).await.is_err());

    init(&f, &client, "notes", true).await;
    // The ledger holds this device, and sync's peers answer for a synced workspace.
    wait(|| async {
        let snapshot = client.snapshot();
        let Some(server) = snapshot.server.up() else {
            return false;
        };
        server
            .devices
            .as_ref()
            .is_some_and(|d| d.len() == 1 && d[0].this_device)
            && server.peers.is_some()
    })
    .await;
    let me = client
        .snapshot()
        .server
        .up()
        .unwrap()
        .devices
        .clone()
        .unwrap()[0]
        .clone();

    let id = client.send(Command::DeviceInvite {
        name: "laptop".into(),
        ttl_secs: Some(3600),
    });
    match outcome(&client, id).await {
        Ok(CommandOutput::Ticket(t)) => assert!(!t.is_empty()),
        other => panic!("expected a ticket, got {other:?}"),
    }

    // A device cannot retire itself; it can change its priority.
    let id = client.send(Command::DeviceRetire {
        selector: me.name.clone(),
    });
    let err = outcome(&client, id).await.unwrap_err();
    assert!(err.message.contains("this device"), "{err:?}");
    let id = client.send(Command::DevicePrioritySet {
        selector: me.device_id.to_string(),
        priority: 7,
    });
    assert_eq!(outcome(&client, id).await, Ok(CommandOutput::Done));
    wait(|| async {
        client
            .snapshot()
            .server
            .up()
            .and_then(|s| s.devices.as_ref().map(|d| d[0].priority))
            == Some(7)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_join_with_a_bad_ticket_says_so_and_makes_nothing() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let dir = f.tmp.path().join("joined");
    let id = client.send(Command::WorkspaceJoin {
        ticket: "not a ticket".into(),
        dir: dir.clone(),
        device_name: Some("phone".into()),
        claim: false,
    });
    let err = outcome(&client, id).await.unwrap_err();
    assert!(!err.message.is_empty(), "{err:?}");
    assert!(current(&client).is_none(), "nothing was selected");
}

#[tokio::test(flavor = "multi_thread")]
async fn workspace_init_sync_toggle_and_switch() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let notes = f.tmp.path().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let id = client.send(Command::WorkspaceInit {
        dir: notes.clone(),
        sync: true,
    });
    outcome(&client, id).await.unwrap();
    wait(|| async { current(&client).is_some_and(|w| w.sync.enabled) }).await;
    let notes = current(&client).unwrap().root;

    let id = client.send(Command::SyncDisable);
    outcome(&client, id).await.unwrap();
    wait(|| async { current(&client).is_some_and(|w| !w.sync.enabled) }).await;

    // Another folder becomes the workspace; then back to the first, which syncs again
    // because it has a sync id.
    let other = f.tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let id = client.send(Command::WorkspaceInit {
        dir: other.clone(),
        sync: false,
    });
    outcome(&client, id).await.unwrap();
    wait(|| async { current(&client).is_some_and(|w| w.root.ends_with("other")) }).await;
    let id = client.send(Command::WorkspaceSelect { dir: notes.clone() });
    outcome(&client, id).await.unwrap();
    wait(|| async { current(&client).is_some_and(|w| w.root == notes && w.sync.enabled) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn service_install_with_a_missing_binary_says_what_to_run() {
    let f = fixture();
    let mut cfg = config(&f);
    let missing = f.tmp.path().join("no-such-dir").join("sapphire-guitest");
    cfg.service_exes.app = missing.clone();
    let client = FrameworkClient::spawn(&tokio::runtime::Handle::current(), cfg, Arc::new(|| {}));
    let id = client.send(Command::ServiceInstall);
    let err = outcome(&client, id).await.unwrap_err();
    assert!(err.message.contains("run: "), "{err:?}");
    assert!(
        err.message.contains(&missing.display().to_string()),
        "{err:?}"
    );
    assert!(err.message.contains("service install"), "{err:?}");
}

/// Accept connections on `endpoint` and never answer them.
async fn hang(endpoint: &Endpoint) -> tokio::task::JoinHandle<()> {
    #[cfg(unix)]
    let listener = sapphire_ipc::bind(endpoint).await.unwrap();
    #[cfg(windows)]
    let mut listener = sapphire_ipc::bind(endpoint).unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok(conn) = listener.accept().await {
            held.push(conn);
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_process_that_never_answers_reads_error_and_does_not_stall_the_loop() {
    let f = fixture();
    let _hung = hang(&f.endpoints.app).await;
    let mut cfg = config(&f);
    cfg.fetch_timeout = Duration::from_millis(300);
    cfg.command_timeout = Duration::from_millis(300);
    let client = FrameworkClient::spawn(&tokio::runtime::Handle::current(), cfg, Arc::new(|| {}));
    // The loop kept ticking: the server reads as not answering.
    wait(|| async {
        let s = client.snapshot();
        matches!(&s.server, Conn::Error(m) if m.contains("did not answer"))
    })
    .await;
    // A command queued behind the hung server still gets an outcome.
    let id = client.send(Command::DeviceInvite {
        name: "laptop".into(),
        ttl_secs: None,
    });
    let err = outcome(&client, id).await.unwrap_err();
    assert!(err.message.contains("did not answer"), "{err:?}");
}

// ── settings (#314) ─────────────────────────────────────────────────────────
//
// `CTX`'s directories are the first test's for the whole binary, so the app server's
// settings files are shared: each test writes keys of its own, or puts them back.

/// An app server run by `serve_restarting`, so `server.restart` rebuilds it in place.
async fn start_restarting_server(f: &Fixture) -> tokio::task::JoinHandle<()> {
    let endpoint = f.endpoints.app.clone();
    let task = tokio::spawn(async move {
        let _ = sapphire_framework_server::serve_restarting(&CTX, (), move |_: &Settings| {
            AppServer::new(&CTX, "0.0.0")
                .endpoint(endpoint.clone())
                .signals(false)
        })
        .await;
    });
    wait(|| async { sapphire_ipc::probe(&f.endpoints.app).await.unwrap() }).await;
    task
}

/// What `ConfigLoad` returns; panics on anything else.
async fn load(client: &FrameworkClient) -> ConfigState {
    let id = client.send(Command::ConfigLoad);
    match outcome(client, id).await {
        Ok(CommandOutput::Config(state)) => state,
        other => panic!("expected the settings, got {other:?}"),
    }
}

/// `key`'s value in `entries`, when it is listed.
fn value_of<'a>(entries: &'a [Entry], key: &str) -> Option<&'a EntryValue> {
    entries.iter().find(|e| e.key == key).map(|e| &e.value)
}

fn set(key: &str, value: Value) -> ConfigEntry {
    ConfigEntry {
        key: key.to_owned(),
        value,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn config_load_returns_schema_and_scopes() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let state = load(&client).await;
    let keys: Vec<&str> = state.schema.iter().map(|d| d.key.as_str()).collect();
    for key in [
        "net.discovery",
        "embed.remote.key",
        "gui.locale",
        "http.listen",
    ] {
        assert!(keys.contains(&key), "{key} missing from {keys:?}");
    }
    assert!(
        value_of(&state.effective, "net.discovery").is_some(),
        "the effective values"
    );
    assert!(state.by_scope.contains_key(&Scope::Device));
    assert!(!state.by_scope.contains_key(&Scope::Workgroup));
    assert!(
        !state.by_scope.contains_key(&Scope::Workspace),
        "no workspace is selected"
    );

    let notes = f.tmp.path().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let id = client.send(Command::WorkspaceInit {
        dir: notes,
        sync: false,
    });
    outcome(&client, id).await.unwrap();
    let state = load(&client).await;
    assert!(state.by_scope.contains_key(&Scope::Workspace));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_and_an_unset_land_in_the_device_file() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let id = client.send(Command::ConfigWrite {
        scope: Scope::Device,
        set: vec![
            set("http.metrics.enabled", Value::Bool(true)),
            set("net.discovery", Value::Bool(false)),
        ],
        unset: Vec::new(),
    });
    let Ok(CommandOutput::Written(written)) = outcome(&client, id).await else {
        panic!("expected a write");
    };
    assert!(
        written.changed.contains(&"net.discovery".to_owned())
            && written.changed.contains(&"http.metrics.enabled".to_owned()),
        "{written:?}"
    );
    let device = &load(&client).await.by_scope[&Scope::Device];
    assert_eq!(
        value_of(device, "net.discovery"),
        Some(&EntryValue::Value(Value::Bool(false)))
    );
    assert_eq!(
        value_of(device, "http.metrics.enabled"),
        Some(&EntryValue::Value(Value::Bool(true)))
    );

    // And an unset takes them back out.
    let id = client.send(Command::ConfigWrite {
        scope: Scope::Device,
        set: Vec::new(),
        unset: vec!["http.metrics.enabled".into(), "net.discovery".into()],
    });
    assert!(
        matches!(outcome(&client, id).await, Ok(CommandOutput::Written(_))),
        "the unset"
    );
    let device = &load(&client).await.by_scope[&Scope::Device];
    for key in ["net.discovery", "http.metrics.enabled"] {
        assert!(
            !matches!(value_of(device, key), Some(EntryValue::Value(_))),
            "{key} is unset: {device:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_write_keeps_its_field_errors() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let id = client.send(Command::ConfigWrite {
        scope: Scope::Device,
        set: vec![
            set("http.mcp.enabled", Value::Bool(true)),
            set("net.discovery", Value::String("not a bool".into())),
        ],
        unset: Vec::new(),
    });
    let err = outcome(&client, id).await.unwrap_err();
    assert!(!err.fields.is_empty(), "{err:?}");
    assert_eq!(err.fields[0].key, "net.discovery");
    // Checked first: nothing was written.
    let device = &load(&client).await.by_scope[&Scope::Device];
    assert!(
        !matches!(
            value_of(device, "http.mcp.enabled"),
            Some(EntryValue::Value(_))
        ),
        "{device:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_unset_writes_nothing() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let id = client.send(Command::ConfigWrite {
        scope: Scope::Device,
        set: vec![set(
            "http.allowed_hosts",
            Value::List(vec![Value::String("notes.example".into())]),
        )],
        unset: vec!["no.such.key".into()],
    });
    let err = outcome(&client, id).await.unwrap_err();
    assert!(err.message.contains("no.such.key"), "{err:?}");
    // The unset was checked before the set was written.
    let device = &load(&client).await.by_scope[&Scope::Device];
    assert!(
        !matches!(
            value_of(device, "http.allowed_hosts"),
            Some(EntryValue::Value(_))
        ),
        "{device:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn restart_app_comes_back_and_the_client_reconnects() {
    let f = fixture();
    let _server = start_restarting_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;
    let pid = client.snapshot().server.up().unwrap().info.pid;

    let id = client.send(Command::Restart);
    assert_eq!(outcome(&client, id).await, Ok(CommandOutput::Done));
    let state = load(&client).await;
    assert!(state.schema.iter().any(|d| d.key == "http.listen"));
    wait(|| async { client.snapshot().server.up().is_some() }).await;
    assert_eq!(
        client.snapshot().server.up().unwrap().info.pid,
        pid,
        "restarted in place"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn restart_app_of_a_server_that_cannot_says_so() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;

    let id = client.send(Command::Restart);
    let err = outcome(&client, id).await.unwrap_err();
    assert!(!err.message.is_empty(), "{err:?}");
    // The refusal was an answer: the server stays up.
    let _ = load(&client).await;
}

/// Drop the device's own `gui.*`: `CTX`'s config directory is shared by every test here, and
/// a device value would override the workspace's.
async fn clear_device_look(client: &FrameworkClient) {
    let id = client.send(Command::ConfigWrite {
        scope: Scope::Device,
        set: Vec::new(),
        unset: vec!["gui".into()],
    });
    assert!(
        matches!(outcome(client, id).await, Ok(CommandOutput::Written(_))),
        "the device's look is cleared"
    );
}

/// The snapshot's value of the window's setting `key`.
fn gui_value(client: &FrameworkClient, key: &str) -> Option<Value> {
    let snapshot = client.snapshot();
    snapshot.server.up()?.gui.get(key).cloned()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_theme_reaches_the_snapshot() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;
    init(&f, &client, "notes", false).await;
    clear_device_look(&client).await;

    let id = client.send(Command::ConfigWrite {
        scope: Scope::Workspace,
        set: vec![set("gui.theme.contrast", Value::String("high".into()))],
        unset: Vec::new(),
    });
    assert!(matches!(
        outcome(&client, id).await,
        Ok(CommandOutput::Written(_))
    ));
    wait(|| async {
        gui_value(&client, "gui.theme.contrast") == Some(Value::String("high".into()))
    })
    .await;
    assert_eq!(
        gui_value(&client, "gui.theme.accent_hue"),
        Some(Value::Int(255))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_language_reaches_the_snapshot() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;
    wait(|| async { gui_value(&client, "gui.locale") == Some(Value::String("system".into())) })
        .await;
    init(&f, &client, "notes", false).await;
    clear_device_look(&client).await;

    let id = client.send(Command::ConfigWrite {
        scope: Scope::Workspace,
        set: vec![set("gui.locale", Value::String("ja".into()))],
        unset: Vec::new(),
    });
    assert!(matches!(
        outcome(&client, id).await,
        Ok(CommandOutput::Written(_))
    ));
    wait(|| async { gui_value(&client, "gui.locale") == Some(Value::String("ja".into())) }).await;
    // The theme's values are still read beside it.
    assert_eq!(
        gui_value(&client, "gui.theme.contrast"),
        Some(Value::String("medium".into()))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_override_is_what_the_snapshot_shows() {
    let f = fixture();
    let _server = start_server(&f).await;
    let client = spawn(&f);
    wait(|| async { client.snapshot().server.up().is_some() }).await;
    init(&f, &client, "notes", false).await;
    clear_device_look(&client).await;

    for (scope, value) in [(Scope::Workspace, "high"), (Scope::Device, "low")] {
        let id = client.send(Command::ConfigWrite {
            scope,
            set: vec![set("gui.theme.contrast", Value::String(value.into()))],
            unset: Vec::new(),
        });
        assert!(matches!(
            outcome(&client, id).await,
            Ok(CommandOutput::Written(_))
        ));
    }
    wait(|| async {
        gui_value(&client, "gui.theme.contrast") == Some(Value::String("low".into()))
    })
    .await;
}
