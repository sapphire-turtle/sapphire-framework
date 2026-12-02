//! `config.*` on the app server (#314): its settings, the framework's and the
//! application's.
//!
//! Since the bridge's settings moved here (#442), the server is their only owner. Each test
//! owns its `AppContext` (the directories are first-writer-wins per context), and its
//! application's keys are named after it.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sapphire_bridge_api::settings::{Entry, EntryValue, Origin};
use sapphire_bridge_api::{
    CONFIG_GET, CONFIG_LIST, CONFIG_SCHEMA, CONFIG_SET, CONFIG_UNSET, ConfigEntry,
    ConfigFieldErrors, ConfigGetParams, ConfigListParams, ConfigListResult, ConfigSchemaResult,
    ConfigSetParams, ConfigUnsetParams, ConfigWriteResult, SettingDef,
};
use sapphire_framework_server::{
    AppServer, AppSettings, Apply, Kind, Process, Scope, Selection, SelectionFile, Settings, Value,
};
use sapphire_ipc::{Client, ClientInfo, Endpoint, Error, RpcError, connect_or_absent};
use sapphire_workspace::AppContext;

/// The application's settings: a note on the device or in the workspace, a level that
/// applies on a restart, and a secret.
struct TestApp(&'static str);

impl AppSettings for TestApp {
    fn defs(&self) -> Vec<SettingDef> {
        let def = |name: &str, kind: Kind, scopes: Vec<Scope>, apply: Apply| SettingDef {
            key: format!("{}.{name}", self.0),
            kind,
            scopes,
            overridable: false,
            apply,
            default: None,
            section: "Test".into(),
            doc: "test".into(),
            process: Process::Bridge,
        };
        vec![
            def(
                "note",
                Kind::String { non_empty: false },
                vec![Scope::Device, Scope::Workspace],
                Apply::Live,
            ),
            def(
                "level",
                Kind::Int { min: 0, max: 10 },
                vec![Scope::Device],
                Apply::Restart,
            ),
            def("token", Kind::Secret, vec![Scope::Device], Apply::Live),
        ]
    }
}

/// A server for one test, and a client of its `config.*`.
struct Fixture {
    tmp: tempfile::TempDir,
    app: &'static str,
    config: Config,
    settings: Settings,
    server: tokio::task::JoinHandle<sapphire_framework_server::Result<()>>,
}

impl Fixture {
    /// Serve `ctx`'s application.
    async fn start(ctx: &'static AppContext) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        ctx.set_cache_dir(tmp.path().join("cache"));
        ctx.set_data_dir(tmp.path().join("data"));
        ctx.set_config_dir(tmp.path().join("config"));
        std::fs::create_dir_all(tmp.path().join("config")).unwrap();
        std::fs::create_dir_all(tmp.path().join("run")).unwrap();
        let endpoint = Endpoint::in_dir(ctx.app_name, tmp.path().join("run"));

        let server = AppServer::new(ctx, "0.0.0")
            .endpoint(endpoint.clone())
            .selection_file(tmp.path().join("selection.toml"))
            .app_settings(Arc::new(TestApp(ctx.app_name)))
            .unwrap();
        let settings = server.settings().expect("read").clone();
        let server = tokio::spawn(server.run());

        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while !sapphire_ipc::probe(&endpoint).await.unwrap() {
            assert!(!server.is_finished(), "the server stopped");
            assert!(
                tokio::time::Instant::now() < deadline,
                "the server never started listening"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let info = ClientInfo {
            kind: "test".into(),
            version: "0.0.0".into(),
            api: sapphire_backend::protocol::API_VERSION,
            app_api: None,
            pid: std::process::id(),
        };
        let (client, _) = connect_or_absent(&endpoint, ctx.app_name, info)
            .await
            .unwrap()
            .expect("the server is listening");
        Fixture {
            config: Config(Arc::new(client)),
            tmp,
            app: ctx.app_name,
            settings,
            server,
        }
    }

    /// The application's key `name`.
    fn key(&self, name: &str) -> String {
        format!("{}.{name}", self.app)
    }

    /// The device's settings file, as it is now; empty when there is none.
    fn device_file(&self) -> String {
        std::fs::read_to_string(self.tmp.path().join("config").join("config.toml"))
            .unwrap_or_default()
    }

    /// Select `root` as the server's workspace.
    fn select(&self, root: &Path) {
        std::fs::create_dir_all(root).unwrap();
        SelectionFile::at(self.tmp.path().join("selection.toml"))
            .save(&Selection {
                root: root.to_path_buf(),
                sync: false,
            })
            .unwrap();
    }

    /// Set `entries` in their home scopes.
    async fn set(&self, entries: &[(&str, Value)]) -> sapphire_ipc::Result<ConfigWriteResult> {
        self.config.set(None, entries, false).await
    }

    /// The workspace's settings file, as it is now; empty when there is none.
    fn workspace_file(&self, root: &Path) -> String {
        std::fs::read_to_string(root.join(format!(".{}", self.app)).join("config.toml"))
            .unwrap_or_default()
    }
}

/// `config.*`, typed, over a connection to the server.
struct Config(Arc<Client>);

impl Config {
    async fn schema(&self) -> sapphire_ipc::Result<Vec<SettingDef>> {
        let schema: ConfigSchemaResult = self.0.call(CONFIG_SCHEMA, serde_json::json!({})).await?;
        Ok(schema.settings)
    }

    async fn list(&self, scope: Option<Scope>) -> sapphire_ipc::Result<Vec<Entry>> {
        let listed: ConfigListResult = self.0.call(CONFIG_LIST, ConfigListParams { scope }).await?;
        Ok(listed.entries)
    }

    async fn get(&self, key: &str) -> sapphire_ipc::Result<Entry> {
        self.0
            .call(
                CONFIG_GET,
                ConfigGetParams {
                    key: key.to_owned(),
                },
            )
            .await
    }

    async fn set(
        &self,
        scope: Option<Scope>,
        entries: &[(&str, Value)],
        dry_run: bool,
    ) -> sapphire_ipc::Result<ConfigWriteResult> {
        let entries = entries
            .iter()
            .map(|(key, value)| ConfigEntry {
                key: (*key).to_owned(),
                value: value.clone(),
            })
            .collect();
        self.0
            .call(
                CONFIG_SET,
                ConfigSetParams {
                    scope,
                    entries,
                    dry_run,
                },
            )
            .await
    }

    async fn unset(
        &self,
        scope: Option<Scope>,
        keys: Vec<String>,
    ) -> sapphire_ipc::Result<ConfigWriteResult> {
        self.0
            .call(
                CONFIG_UNSET,
                ConfigUnsetParams {
                    scope,
                    keys,
                    dry_run: false,
                },
            )
            .await
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// The JSON-RPC error a call failed with.
fn rpc<T: std::fmt::Debug>(result: sapphire_ipc::Result<T>) -> RpcError {
    match result {
        Err(Error::Rpc(e)) => e,
        other => panic!("expected an RPC error, got {other:?}"),
    }
}

fn keys(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.key.as_str()).collect()
}

static CTX_SCHEMA: AppContext = AppContext::new("cfgschema");

#[tokio::test(flavor = "multi_thread")]
async fn the_schema_is_the_servers_alone() {
    let f = Fixture::start(&CTX_SCHEMA).await;

    let schema = f.config.schema().await.unwrap();
    let mut seen = std::collections::HashSet::new();
    for def in &schema {
        assert_eq!(def.process, Process::App, "{}", def.key);
        assert!(seen.insert(def.key.as_str()), "{} twice", def.key);
    }
    // The endpoint's, the embedder's and the window's, which were the bridge's (#442).
    for key in [
        "net.discovery",
        "embed.remote.key",
        "gui.theme.contrast",
        "gui.locale",
    ] {
        assert!(seen.contains(key), "{key}");
    }
    let shown: Vec<&str> = schema
        .iter()
        .map(|d| d.key.as_str())
        .filter(|k| !["net.", "embed.", "gui."].iter().any(|p| k.starts_with(p)))
        .collect();
    assert_eq!(
        shown,
        vec![
            "http.listen",
            "http.allowed_hosts",
            "http.mcp.enabled",
            "http.metrics.enabled",
            "update.check",
            "cfgschema.note",
            "cfgschema.level",
            "cfgschema.token",
        ]
    );
}

static CTX_LIST: AppContext = AppContext::new("cfglist");

#[tokio::test(flavor = "multi_thread")]
async fn list_filters_by_scope() {
    let f = Fixture::start(&CTX_LIST).await;
    let root = f.tmp.path().join("workspace");
    f.select(&root);
    f.config
        .set(
            Some(Scope::Workspace),
            &[(&f.key("note"), Value::String("in the workspace".into()))],
            false,
        )
        .await
        .unwrap();
    // The selected workspace's file, as the server's own selection file names it.
    let text = f.workspace_file(&root);
    assert!(text.contains("in the workspace"), "{text}");

    let all = f.config.list(None).await.unwrap();
    let all = keys(&all);
    assert_eq!(all.first(), Some(&"http.listen"), "{all:?}");
    assert!(all.contains(&"cfglist.note"), "{all:?}");
    assert!(all.contains(&"gui.locale"), "{all:?}");

    let workspace = f.config.list(Some(Scope::Workspace)).await.unwrap();
    assert_eq!(keys(&workspace), vec!["cfglist.note"]);
    assert_eq!(
        workspace[0].value,
        EntryValue::Value(Value::String("in the workspace".into()))
    );
    assert!(f.config.list(Some(Scope::Device)).await.unwrap().is_empty());
}

static CTX_GUI: AppContext = AppContext::new("cfggui");

#[tokio::test(flavor = "multi_thread")]
async fn the_look_is_the_workspaces_and_a_device_may_override_it() {
    let f = Fixture::start(&CTX_GUI).await;
    let root = f.tmp.path().join("workspace");
    f.select(&root);

    let contrast = "gui.theme.contrast";
    f.set(&[(contrast, Value::String("high".into()))])
        .await
        .unwrap();
    assert!(
        f.workspace_file(&root).contains("contrast = \"high\""),
        "its home is the workspace: {}",
        f.workspace_file(&root)
    );
    let entry = f.config.get(contrast).await.unwrap();
    assert_eq!(entry.origin, Origin::Scope(Scope::Workspace));

    f.config
        .set(
            Some(Scope::Device),
            &[(contrast, Value::String("low".into()))],
            false,
        )
        .await
        .unwrap();
    let entry = f.config.get(contrast).await.unwrap();
    assert_eq!(entry.value, EntryValue::Value(Value::String("low".into())));
    assert_eq!(entry.origin, Origin::Scope(Scope::Device));
}

static CTX_BAD: AppContext = AppContext::new("cfgbad");

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_with_a_bad_value_writes_nothing() {
    let f = Fixture::start(&CTX_BAD).await;

    let e = rpc(f
        .set(&[
            (&f.key("note"), Value::String("x".into())),
            (&f.key("level"), Value::Int(99)),
        ])
        .await);
    assert!(e.message.contains("cfgbad.level"), "{}", e.message);
    assert!(!f.device_file().contains("note"), "{}", f.device_file());

    let e = rpc(f.set(&[("nope.x", Value::Bool(true))]).await);
    assert!(e.message.contains("nope.x"), "{}", e.message);
}

static CTX_ROUND: AppContext = AppContext::new("cfground");

#[tokio::test(flavor = "multi_thread")]
async fn a_key_is_set_read_and_unset() {
    let f = Fixture::start(&CTX_ROUND).await;

    f.set(&[(&f.key("note"), Value::String("hello".into()))])
        .await
        .unwrap();
    let entry = f.config.get(&f.key("note")).await.unwrap();
    assert_eq!(
        entry.value,
        EntryValue::Value(Value::String("hello".into()))
    );
    let result = f.config.unset(None, vec![f.key("note")]).await.unwrap();
    assert_eq!(result.changed, vec!["cfground.note"]);
    let entry = f.config.get(&f.key("note")).await.unwrap();
    assert_eq!(entry.value, EntryValue::Unset);
    assert!(f.config.get("gui.flag").await.is_err(), "nobody's key");
}

static CTX_LIVE: AppContext = AppContext::new("cfglive");
#[tokio::test(flavor = "multi_thread")]
async fn a_live_write_updates_settings() {
    let f = Fixture::start(&CTX_LIVE).await;
    let mut changed = f.settings.changed();

    let result = f
        .set(&[(&f.key("note"), Value::String("now".into()))])
        .await
        .unwrap();
    assert!(result.pending_restart.is_empty(), "{result:?}");
    assert!(changed.has_changed().unwrap());
    changed.mark_unchanged();
    assert_eq!(
        f.settings.get_as::<String>("cfglive.note").as_deref(),
        Some("now")
    );

    let result = f.set(&[(&f.key("level"), Value::Int(4))]).await.unwrap();
    assert_eq!(result.pending_restart, vec!["cfglive.level"]);
    assert!(
        !changed.has_changed().unwrap(),
        "a restart key announces nothing"
    );
    assert_eq!(
        f.settings.get("cfglive.level"),
        None,
        "kept until the restart"
    );
    let entry = f.config.get("cfglive.level").await.unwrap();
    assert_eq!(entry.value, EntryValue::Value(Value::Int(4)));
    assert!(entry.pending_restart);
}

static CTX_RACE: AppContext = AppContext::new("cfgrace");

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_writes_both_land() {
    let f = Fixture::start(&CTX_RACE).await;
    let (note, level) = (f.key("note"), f.key("level"));

    for round in 0..20 {
        let a = [(note.as_str(), Value::String(format!("round {round}")))];
        let b = [(level.as_str(), Value::Int(round % 10))];
        let (a, b) = tokio::join!(f.set(&a), f.set(&b));
        a.unwrap();
        b.unwrap();
        let text = f.device_file();
        assert!(text.contains(&format!("\"round {round}\"")), "{text}");
        assert!(text.contains(&format!("level = {}", round % 10)), "{text}");
    }
}

static CTX_FIELDS: AppContext = AppContext::new("cfgfields");

#[tokio::test(flavor = "multi_thread")]
async fn an_app_key_error_carries_its_field_errors() {
    let f = Fixture::start(&CTX_FIELDS).await;

    for dry_run in [false, true] {
        let result = f
            .config
            .set(None, &[(&f.key("level"), Value::Int(99))], dry_run)
            .await;
        let fields = ConfigFieldErrors::from_data(rpc(result).data.as_ref()).expect("field errors");
        assert_eq!(fields.fields.len(), 1, "{fields:?}");
        assert_eq!(fields.fields[0].key, f.key("level"));
    }
}
