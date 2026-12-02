//! The app server's settings (#314): the framework's keys and the application's, in one
//! registry.
//!
//! The framework owns `http.*` and `update.check`, all on the device and all read once at
//! start. The application owns the keys under its own name and under the top-level names it
//! declares, on the device or in the workspace; it says what they are ([`AppSettings`]) and
//! the framework says where they live:
//!
//! | Scope | File |
//! |---|---|
//! | Device | `<config dir>/config.toml` |
//! | Workspace | `{root}/.{app}/config.toml`, of the workspace selected at the time |
//! | Secrets | `<config dir>/secrets/<key>`, owner-only |
//!
//! The device's file is the application's own `config.toml` too: the framework reads and
//! checks only its own tables (`[http]`, `[update]`) and the application's keys, and a
//! write changes only the keys it names, leaving everything else in the file as it was.
//!
//! `config.toml` replaces `server.toml`, whose layout it keeps: [`migrate`] moves the old
//! file's tables over once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use sapphire_framework_settings::{
    Apply, FieldError, Kind, Process, Registry, Scope, SettingDef, SettingsOwner, Staged,
    StartState, Value,
};
use sapphire_workspace::AppContext;
use tokio::sync::watch;

use crate::config::{MCP_MOVED, SERVER_CONFIG_FILE};
use crate::error::{Error, Result};
use crate::selection::SelectionFile;

/// The file `config.toml` replaces, and what it is renamed to once migrated.
const OLD_CONFIG_FILE: &str = "server.toml";
const OLD_CONFIG_BACKUP: &str = "server.toml.v1";

/// What `workspace()` says with no workspace to put the file in.
const NO_WORKSPACE: &str = "no workspace is selected";

/// Top-level names the framework keeps for itself, whether or not it defines keys there.
const FRAMEWORK_NAMES: [&str; 5] = sapphire_framework_settings::SERVER_NAMES;

/// The framework's tables the device file is checked under: the names it defines keys in.
/// Every other name in the file is the application's business (an application keeps its
/// own `[workspace]` there, say).
const CHECKED_NAMES: [&str; 5] = ["http", "update", "net", "embed", "gui"];

/// The endpoint's, the embedder's and the window's tables, the framework's since they left
/// the bridge (#442).
pub(crate) const NODE_NAMES: [&str; 3] = ["net", "embed", "gui"];

/// An application's own settings: what they are, and a check of the edited files as a
/// whole.
///
/// Every key starts with the application's name and a dot, or with one of the top-level
/// names it declares ([`names`](AppSettings::names)); it lives on the device or in the
/// workspace (not in the workgroup), and a secret lives on the device only. Where the files
/// are is the framework's business. `()` is an application with no settings of its own.
pub trait AppSettings: Send + Sync + 'static {
    /// The application's settings, in the order a listing shows them.
    fn defs(&self) -> Vec<SettingDef>;

    /// The top-level names the application takes beside its own: tables such as
    /// `anthropic` for `[anthropic]`, or a bare key such as `day_boundary_hour`. None of
    /// them may be one the framework or the bridge keeps.
    fn names(&self) -> &[&str] {
        &[]
    }

    /// The HTTP endpoints the application serves with
    /// [`AppServer::http_endpoint`](crate::AppServer::http_endpoint): each gets an
    /// `http.<name>.enabled` setting, off by default, and is served at `/<name>` only while
    /// it is on.
    fn http_endpoints(&self) -> Vec<HttpEndpoint> {
        Vec::new()
    }

    /// Check the edited files as a whole, before anything is written; also run once when
    /// the server starts, against the files as they are.
    ///
    /// `files` says where the application's files are; `staged.read(path)` gives a file as
    /// the write would leave it, falling back to what is on disk for a file the write does
    /// not touch.
    fn validate(
        &self,
        _files: &AppFiles,
        _staged: &Staged,
    ) -> std::result::Result<(), Vec<FieldError>> {
        Ok(())
    }
}

/// An HTTP endpoint an application declares ([`AppSettings::http_endpoints`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpEndpoint {
    /// Its path and its setting's name: served at `/<name>`, turned on by
    /// `http.<name>.enabled`. Lowercase letters, digits, `-` and `_`.
    pub name: String,
    /// What it serves, for its setting's help text.
    pub doc: String,
}

impl HttpEndpoint {
    /// The endpoint `name`, its switch described by `doc`.
    pub fn new(name: impl Into<String>, doc: impl Into<String>) -> HttpEndpoint {
        HttpEndpoint {
            name: name.into(),
            doc: doc.into(),
        }
    }

    /// The setting that turns it on.
    pub(crate) fn key(&self) -> String {
        endpoint_key(&self.name)
    }
}

/// The setting that turns the endpoint `name` on.
pub(crate) fn endpoint_key(name: &str) -> String {
    format!("http.{name}.enabled")
}

/// The names under `[http]` the framework's own settings take: no endpoint may use them.
pub(crate) const HTTP_NAMES: [&str; 4] = ["listen", "allowed_hosts", "mcp", "metrics"];

/// Where an application's settings files are, for [`AppSettings::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppFiles {
    device: PathBuf,
    workspace: Option<PathBuf>,
}

impl AppFiles {
    /// The device's file, `<config dir>/config.toml`.
    pub fn device(&self) -> &Path {
        &self.device
    }

    /// The selected workspace's file, `{root}/.{app}/config.toml`; `None` when no
    /// workspace is selected.
    pub fn workspace(&self) -> Option<&Path> {
        self.workspace.as_deref()
    }
}

impl AppSettings for () {
    fn defs(&self) -> Vec<SettingDef> {
        Vec::new()
    }
}

/// Where the app server's settings live.
#[derive(Clone, Debug)]
pub(crate) struct SettingsFiles {
    config_dir: PathBuf,
    app_name: &'static str,
    selection: SelectionFile,
}

impl SettingsFiles {
    /// `ctx`'s application's files; an error while its config directory is unresolved.
    #[cfg(test)]
    pub(crate) fn for_app(ctx: &AppContext) -> Result<SettingsFiles> {
        SettingsFiles::with_selection(ctx, SelectionFile::for_app(ctx))
    }

    /// [`for_app`](Self::for_app), with the selected workspace read from `selection`: the
    /// server's own, where a fixture moved it.
    pub(crate) fn with_selection(
        ctx: &AppContext,
        selection: SelectionFile,
    ) -> Result<SettingsFiles> {
        let config_dir = ctx.try_config_dir().ok_or_else(|| {
            Error::Config(format!(
                "{} has no config directory, so no settings",
                ctx.app_name
            ))
        })?;
        Ok(SettingsFiles {
            config_dir: config_dir.to_path_buf(),
            app_name: ctx.app_name,
            selection,
        })
    }

    /// The device's file.
    pub(crate) fn device(&self) -> PathBuf {
        self.config_dir.join(SERVER_CONFIG_FILE)
    }

    /// The selected workspace's file, as the selection is now: a selection that changes
    /// moves the workspace scope with it.
    pub(crate) fn workspace(&self) -> Result<PathBuf> {
        match self.selection.load(self.app_name)? {
            Some(selection) => Ok(selection
                .root
                .join(format!(".{}", self.app_name))
                .join("config.toml")),
            None => Err(Error::Config(NO_WORKSPACE.to_owned())),
        }
    }

    /// The application's files, as its `validate` is told them now.
    fn app_files(&self) -> AppFiles {
        AppFiles {
            device: self.device(),
            workspace: self.workspace().ok(),
        }
    }

    /// The owner-only file of the secret `key`.
    pub(crate) fn secret(&self, key: &str) -> PathBuf {
        self.config_dir.join("secrets").join(key)
    }

    /// The file of `scope`, as an owner answers it.
    fn scope_file(&self, scope: Scope) -> sapphire_framework_settings::Result<PathBuf> {
        match scope {
            Scope::Device => Ok(self.device()),
            Scope::Workspace => self
                .workspace()
                .map_err(|e| std::io::Error::other(e.to_string()).into()),
            Scope::Workgroup => Err(std::io::Error::other(format!(
                "the {} server has no workgroup scope",
                self.app_name
            ))
            .into()),
        }
    }
}

/// The framework's settings, in the order a listing shows them: the application's
/// `endpoints` get their switches after the framework's own.
fn framework_defs(endpoints: &[HttpEndpoint]) -> Vec<SettingDef> {
    let def = |key: &str, kind: Kind, default: Option<Value>, doc: &str| SettingDef {
        key: key.into(),
        kind,
        scopes: vec![Scope::Device],
        overridable: false,
        apply: Apply::Restart,
        default,
        section: "Server".into(),
        doc: doc.into(),
        process: Process::App,
    };
    let mut defs = vec![
        def(
            "http.listen",
            Kind::SocketAddr,
            None,
            "Where the HTTP listener binds; unset = the application's default address",
        ),
        def(
            "http.allowed_hosts",
            Kind::List {
                item: Box::new(Kind::String { non_empty: true }),
            },
            None,
            "The Host names clients reach the server by, beyond loopback",
        ),
        def(
            "http.mcp.enabled",
            Kind::Bool,
            Some(Value::Bool(false)),
            "Serve the application's MCP tools at /mcp, behind an API key's token",
        ),
        def(
            "http.metrics.enabled",
            Kind::Bool,
            Some(Value::Bool(false)),
            "Serve Prometheus metrics at /metrics, without a token",
        ),
    ];
    defs.extend(endpoints.iter().map(|endpoint| {
        def(
            &endpoint.key(),
            Kind::Bool,
            Some(Value::Bool(false)),
            &endpoint.doc,
        )
    }));
    defs.push(def(
        "update.check",
        Kind::Bool,
        Some(Value::Bool(true)),
        "Look for newer releases of the application, at start and once a day",
    ));
    defs.extend(node_defs());
    defs.extend(gui_defs());
    defs
}

/// The theme and the language of the app's window (#442): the workspace's, so every device
/// of it looks the same, and a device may override them. The server stores them and never
/// reads them; the window does.
pub(crate) fn gui_defs() -> Vec<SettingDef> {
    use sapphire_bridge_api::settings::gui;

    let def = |key: &str, kind: Kind, default: Value, doc: &str| SettingDef {
        key: key.into(),
        kind,
        scopes: vec![Scope::Workspace],
        overridable: true,
        apply: Apply::Live,
        default: Some(default),
        section: "Appearance".into(),
        doc: doc.into(),
        process: Process::App,
    };
    let choices = |c: &[&str]| Kind::Enum {
        choices: c.iter().map(|s| (*s).to_owned()).collect(),
    };
    vec![
        def(
            gui::THEME_PREFERENCE,
            choices(&["system", "light", "dark"]),
            Value::String("system".into()),
            "Light, dark, or the system's",
        ),
        def(
            gui::THEME_CONTRAST,
            choices(&["low", "medium", "high"]),
            Value::String("medium".into()),
            "How far apart text and background are",
        ),
        def(
            gui::THEME_ACCENT,
            choices(&gui::ACCENT_CHOICES),
            Value::String("default".into()),
            "The accent: the default, one of the theme's colours, or custom (its hue and chroma)",
        ),
        def(
            gui::THEME_ACCENT_HUE,
            Kind::Int { min: 0, max: 360 },
            Value::Int(255),
            "A custom accent's hue, in degrees",
        ),
        def(
            gui::THEME_ACCENT_CHROMA,
            Kind::Int { min: 0, max: 250 },
            Value::Int(150),
            "A custom accent's chroma, in thousandths",
        ),
        def(
            gui::LOCALE,
            Kind::String { non_empty: true },
            Value::String("system".into()),
            "The language: system, or a language tag such as ja or en-US",
        ),
    ]
}

/// The endpoint's (`net.*`) and the embedder's (`embed.*`) settings (#442, spec §6, §8).
///
/// `net.relays` and `net.use_default_relays` may be set in the workspace too: there they are
/// announced to every member and merged with the device's, as the workgroup's were. The
/// embedding models are the workspace's, so the vectors of a workspace agree on every device;
/// the switches, the weights' format and their cache are the device's.
pub(crate) fn node_defs() -> Vec<SettingDef> {
    use sapphire_bridge_api::{
        DEFAULT_DIMENSION, DEFAULT_MAX_TOKENS, LOCAL_MODEL, MAX_TOKENS, QType,
    };

    let net = sapphire_framework_net::net::NetConfig::default();
    let def = |key: &str,
               kind: Kind,
               scopes: &[Scope],
               apply: Apply,
               default: Option<Value>,
               section: &str,
               doc: &str| SettingDef {
        key: key.into(),
        kind,
        scopes: scopes.to_vec(),
        overridable: false,
        apply,
        default,
        section: section.into(),
        doc: doc.into(),
        process: Process::App,
    };
    let int = |min: i64, max: i64| Kind::Int { min, max };
    let device = &[Scope::Device][..];
    let workspace = &[Scope::Workspace][..];
    let announced = &[Scope::Device, Scope::Workspace][..];
    vec![
        def(
            "net.discovery",
            Kind::Bool,
            device,
            Apply::Restart,
            Some(Value::Bool(net.discovery)),
            "Network",
            "Use discovery services to find peers",
        ),
        def(
            "net.relays",
            Kind::List {
                item: Box::new(Kind::Url),
            },
            announced,
            Apply::Restart,
            Some(Value::List(Vec::new())),
            "Network",
            "Relay URLs to use, in addition to the public ones; in the workspace, announced to every device",
        ),
        def(
            "net.use_default_relays",
            Kind::Bool,
            announced,
            Apply::Restart,
            Some(Value::Bool(net.use_default_relays)),
            "Network",
            "Keep the public relays on alongside `net.relays`; off only when the device and the workspace both say so",
        ),
        def(
            "embed.cache_dir",
            Kind::Path,
            device,
            Apply::Live,
            None,
            "Embedding",
            "Where the local model's files are cached; unset = the Hugging Face cache (the app's own on a phone)",
        ),
        def(
            "embed.local.enabled",
            Kind::Bool,
            device,
            Apply::Live,
            None,
            "Embedding",
            "Switch for the local model; unset = on when it is configured and the CPU has AVX2",
        ),
        def(
            "embed.local.qtype",
            Kind::Enum {
                choices: QType::ALL.iter().map(|q| q.as_str().to_owned()).collect(),
            },
            device,
            Apply::Live,
            None,
            "Embedding",
            "How this device holds the local model's weights; unset = f16",
        ),
        def(
            "embed.remote.enabled",
            Kind::Bool,
            device,
            Apply::Live,
            None,
            "Embedding",
            "Switch for the remote model; unset = on when it is configured",
        ),
        def(
            "embed.local.model",
            Kind::Enum {
                choices: vec![LOCAL_MODEL.to_owned()],
            },
            workspace,
            Apply::Live,
            None,
            "Embedding",
            "The local model; setting it configures the local slot",
        ),
        def(
            "embed.local.dimension",
            int(64, 2048),
            workspace,
            Apply::Live,
            Some(Value::Int(i64::from(DEFAULT_DIMENSION))),
            "Embedding",
            "Output dimension of the local model",
        ),
        def(
            "embed.local.max_tokens",
            int(1, MAX_TOKENS as i64),
            workspace,
            Apply::Live,
            Some(Value::Int(DEFAULT_MAX_TOKENS as i64)),
            "Embedding",
            "Content tokens the local model keeps",
        ),
        def(
            "embed.remote.endpoint",
            Kind::Url,
            workspace,
            Apply::Live,
            None,
            "Embedding",
            "The remote endpoint's base URL; setting it configures the remote slot",
        ),
        def(
            "embed.remote.model",
            Kind::String { non_empty: true },
            workspace,
            Apply::Live,
            None,
            "Embedding",
            "The remote model's name at the endpoint",
        ),
        def(
            "embed.remote.dimension",
            int(1, 65536),
            workspace,
            Apply::Live,
            None,
            "Embedding",
            "Output dimension of the remote model",
        ),
        def(
            "embed.remote.key",
            Kind::Secret,
            device,
            Apply::Live,
            None,
            "Embedding",
            "The remote endpoint's API key",
        ),
    ]
}

/// The framework as a settings owner, with the switches of the application's HTTP
/// endpoints.
struct FrameworkOwner {
    files: SettingsFiles,
    endpoints: Vec<HttpEndpoint>,
}

impl SettingsOwner for FrameworkOwner {
    fn defs(&self) -> Vec<SettingDef> {
        framework_defs(&self.endpoints)
    }

    fn file(&self, scope: Scope) -> sapphire_framework_settings::Result<PathBuf> {
        self.files.scope_file(scope)
    }

    fn secret_file(&self, key: &str) -> sapphire_framework_settings::Result<PathBuf> {
        Ok(self.files.secret(key))
    }

    fn validate(&self, staged: &Staged) -> std::result::Result<(), Vec<FieldError>> {
        check_device_file(&self.files, staged, &self.endpoints)
    }
}

/// The application as a settings owner, in the framework's files.
struct AppOwner {
    files: SettingsFiles,
    app: Arc<dyn AppSettings>,
}

impl SettingsOwner for AppOwner {
    fn defs(&self) -> Vec<SettingDef> {
        self.app
            .defs()
            .into_iter()
            .map(|def| SettingDef {
                process: Process::App,
                ..def
            })
            .collect()
    }

    fn file(&self, scope: Scope) -> sapphire_framework_settings::Result<PathBuf> {
        self.files.scope_file(scope)
    }

    fn secret_file(&self, key: &str) -> sapphire_framework_settings::Result<PathBuf> {
        Ok(self.files.secret(key))
    }

    fn validate(&self, staged: &Staged) -> std::result::Result<(), Vec<FieldError>> {
        self.app.validate(&self.files.app_files(), staged)
    }
}

/// The app server's registry: the framework (owner 0) and the application (owner 1).
///
/// A declared name the framework or the bridge keeps, an HTTP endpoint named like one of
/// the framework's `http.*` settings or badly, an application key outside `<app_name>.`
/// and the declared names, or one the workgroup may hold, is
/// [`InvalidDef`](sapphire_framework_settings::Error::InvalidDef).
pub(crate) fn registry(
    ctx: &AppContext,
    files: &SettingsFiles,
    app: Arc<dyn AppSettings>,
) -> sapphire_framework_settings::Result<Registry> {
    let names: Vec<String> = app.names().iter().map(|n| (*n).to_owned()).collect();
    for name in &names {
        let invalid = |message: String| sapphire_framework_settings::Error::InvalidDef {
            key: name.clone(),
            message,
        };
        if name.is_empty() || name.contains('.') {
            return Err(invalid(
                "an application's top-level name is one segment, without a dot".to_owned(),
            ));
        }
        if FRAMEWORK_NAMES.contains(&name.as_str()) || NODE_NAMES.contains(&name.as_str()) {
            return Err(invalid(format!(
                "`{name}` is kept by the framework, not an application's"
            )));
        }
    }
    let endpoints = app.http_endpoints();
    for (i, endpoint) in endpoints.iter().enumerate() {
        let invalid = |message: String| sapphire_framework_settings::Error::InvalidDef {
            key: endpoint.key(),
            message,
        };
        let name = endpoint.name.as_str();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err(invalid(
                "an endpoint's name is lowercase letters, digits, `-` and `_`".to_owned(),
            ));
        }
        if HTTP_NAMES.contains(&name) {
            return Err(invalid(format!(
                "`http.{name}` is the framework's, not an endpoint's"
            )));
        }
        if endpoints[..i].iter().any(|e| e.name == endpoint.name) {
            return Err(sapphire_framework_settings::Error::Duplicate(
                endpoint.key(),
            ));
        }
    }
    let prefix = format!("{}.", ctx.app_name);
    for def in app.defs() {
        let invalid = |message: String| sapphire_framework_settings::Error::InvalidDef {
            key: def.key.clone(),
            message,
        };
        let top = def.key.split('.').next().unwrap_or_default();
        if !def.key.starts_with(&prefix) && !names.iter().any(|n| n == top) {
            return Err(invalid(format!(
                "an application's key starts with `{prefix}` or a top-level name it declares"
            )));
        }
        if def.scopes.contains(&Scope::Workgroup) {
            return Err(invalid(
                "an application's key lives on the device or in the workspace, not in the workgroup"
                    .to_owned(),
            ));
        }
    }
    let mut reserved: Vec<(&str, usize)> = FRAMEWORK_NAMES.iter().map(|n| (*n, 0)).collect();
    reserved.extend(NODE_NAMES.iter().map(|n| (*n, 0)));
    reserved.push((ctx.app_name, 1));
    reserved.extend(names.iter().map(|n| (n.as_str(), 1)));
    Registry::new(
        vec![
            Arc::new(FrameworkOwner {
                files: files.clone(),
                endpoints,
            }),
            Arc::new(AppOwner {
                files: files.clone(),
                app,
            }),
        ],
        &reserved,
    )
}

/// The device file's framework part: the old `[mcp]` table, unknown keys under `[http]` and
/// `[update]`, and framework values of the wrong kind. Every other table — the
/// application's own config shares the file — is left alone.
///
/// Values are never quoted back: the message names the key and the file only.
fn check_device_file(
    files: &SettingsFiles,
    staged: &Staged,
    endpoints: &[HttpEndpoint],
) -> std::result::Result<(), Vec<FieldError>> {
    let path = files.device();
    let failure = |key: Option<String>, message: String| FieldError {
        key,
        file: Some(path.clone()),
        message,
    };
    let text = match staged.read(&path) {
        Ok(Some(text)) => text,
        Ok(None) => return Ok(()),
        Err(e) => return Err(vec![failure(None, e.to_string())]),
    };
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(e) => {
            return Err(vec![failure(
                None,
                sapphire_framework_settings::describe_toml_error(&text, e.span(), e.message()),
            )]);
        }
    };
    let defs = framework_defs(endpoints);
    let mut errors = Vec::new();
    for (name, item) in &table {
        if name == "mcp" {
            errors.push(failure(None, MCP_MOVED.to_owned()));
        } else if CHECKED_NAMES.contains(&name.as_str()) {
            let mut leaves = Vec::new();
            leaves_of(name.clone(), item, &mut leaves);
            for (key, value) in leaves {
                let in_file = format!("in {}", path.display());
                match defs.iter().find(|d| d.key == key) {
                    None => errors.push(failure(Some(key), format!("unknown setting {in_file}"))),
                    Some(def) => {
                        if !accepts(&def.kind, value) {
                            errors.push(failure(
                                Some(key),
                                format!("the value {in_file} is not a valid one"),
                            ));
                        }
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Every non-table value under `item`, by its dotted path.
fn leaves_of<'a>(path: String, item: &'a toml::Value, out: &mut Vec<(String, &'a toml::Value)>) {
    match item {
        toml::Value::Table(table) => {
            for (name, child) in table {
                leaves_of(format!("{path}.{name}"), child, out);
            }
        }
        other => out.push((path, other)),
    }
}

/// Whether a TOML value is one `kind` accepts.
fn accepts(kind: &Kind, value: &toml::Value) -> bool {
    to_value(value).is_some_and(|v| kind.check(&v).is_ok())
}

/// A TOML value as a setting value; floats, datetimes and tables are none.
fn to_value(value: &toml::Value) -> Option<Value> {
    match value {
        toml::Value::String(s) => Some(Value::String(s.clone())),
        toml::Value::Integer(i) => Some(Value::Int(*i)),
        toml::Value::Boolean(b) => Some(Value::Bool(*b)),
        toml::Value::Array(items) => items
            .iter()
            .map(to_value)
            .collect::<Option<_>>()
            .map(Value::List),
        _ => None,
    }
}

/// Move `<config_dir>/server.toml` into `config.toml`, keeping the old file as
/// `server.toml.v1`.
///
/// With no `config.toml`, the old file's text becomes it unchanged. With one — the
/// application's own config shares the file — the old file's tables are merged in, the
/// existing file's comments and content kept: a key it already has wins, with a warning
/// naming the key. A rename that fails once the new file is written is a warning (the old
/// file may be held open); the next start merges it again, changing nothing.
pub(crate) fn migrate(config_dir: &Path) -> Result<()> {
    let new = config_dir.join(SERVER_CONFIG_FILE);
    let old = config_dir.join(OLD_CONFIG_FILE);
    let text = match std::fs::read_to_string(&old) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::Io(e)),
    };
    let merged = match std::fs::read_to_string(&new) {
        Ok(existing) => {
            let mut doc = parse_doc(&new, &existing)?;
            let from = parse_doc(&old, &text)?;
            let mut kept = Vec::new();
            merge_tables(doc.as_table_mut(), from.as_table(), "", &mut kept);
            for key in kept {
                tracing::warn!(
                    "{key} is in both {} and {}; the value in {} is kept",
                    old.display(),
                    new.display(),
                    new.display()
                );
            }
            doc.to_string()
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => text,
        Err(e) => return Err(Error::Io(e)),
    };
    sapphire_framework_settings::write_atomic(&new, &merged)?;
    let backup = config_dir.join(OLD_CONFIG_BACKUP);
    match std::fs::rename(&old, &backup) {
        Ok(()) => tracing::info!(
            "{} moved to {}; the old file is kept as {OLD_CONFIG_BACKUP}",
            old.display(),
            new.display()
        ),
        Err(e) => tracing::warn!(
            "{} moved to {}, but it could not be renamed to {OLD_CONFIG_BACKUP}: {e}",
            old.display(),
            new.display()
        ),
    }
    Ok(())
}

/// `text`, the content of `path`, as an editable document.
fn parse_doc(path: &Path, text: &str) -> Result<toml_edit::DocumentMut> {
    text.parse::<toml_edit::DocumentMut>().map_err(|e| {
        sapphire_framework_settings::Error::Unparsable {
            file: path.to_path_buf(),
            message: sapphire_framework_settings::describe_toml_error(text, e.span(), e.message()),
        }
        .into()
    })
}

/// Add to `into` what `from` holds and it does not, table by table; a key both hold keeps
/// `into`'s value and is pushed, dotted under `prefix`, to `kept`.
fn merge_tables(
    into: &mut dyn toml_edit::TableLike,
    from: &dyn toml_edit::TableLike,
    prefix: &str,
    kept: &mut Vec<String>,
) {
    for (name, item) in from.iter() {
        let key = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}.{name}")
        };
        match into.get_mut(name) {
            None => {
                let mut item = item.clone();
                unplace(&mut item);
                into.insert(name, item);
            }
            Some(existing) => match (existing.as_table_like_mut(), item.as_table_like()) {
                (Some(existing), Some(item)) => merge_tables(existing, item, &key, kept),
                _ => kept.push(key),
            },
        }
    }
}

/// Clear the positions a table brought from its own document, so it is written after what
/// the document it joins already holds.
fn unplace(item: &mut toml_edit::Item) {
    fn table(table: &mut toml_edit::Table) {
        table.set_position(None);
        for (_, child) in table.iter_mut() {
            unplace(child);
        }
    }
    match item {
        toml_edit::Item::Table(t) => table(t),
        toml_edit::Item::ArrayOfTables(array) => array.iter_mut().for_each(table),
        _ => {}
    }
}

/// A Rust type a setting's value reads as, for [`Settings::get_as`].
pub trait FromValue: Sized {
    /// `value` as this type, or `None` when it is of another kind.
    fn from_value(value: Value) -> Option<Self>;
}

impl FromValue for bool {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::Bool(b) => Some(b),
            _ => None,
        }
    }
}

impl FromValue for i64 {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::Int(i) => Some(i),
            _ => None,
        }
    }
}

impl FromValue for String {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
}

impl FromValue for Vec<String> {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::List(items) => items.into_iter().map(String::from_value).collect(),
            _ => None,
        }
    }
}

/// The app server's settings as the running server sees them: a cheap, clonable handle.
///
/// Keys that apply on a restart keep the values they had when the server started; keys
/// that apply live follow every write, a change of the selected workspace and a change sync
/// or an edit makes to its `config.toml`, and [`changed`](Self::changed) announces it.
///
/// A key that applies on a restart is pending while its value differs from the one the
/// server started with, so switching to a workspace whose file holds another value for a
/// workspace key of that kind makes it pending too.
#[derive(Clone)]
pub struct Settings {
    inner: Arc<Inner>,
}

struct Inner {
    /// Where the files are, for what the registry does not answer: a secret's value.
    files: SettingsFiles,
    registry: Registry,
    start: StartState,
    /// Effective values, secrets and unset keys left out.
    values: RwLock<BTreeMap<String, Value>>,
    changed: watch::Sender<u64>,
}

impl std::fmt::Debug for Settings {
    // Never the values: they are the user's.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings").finish_non_exhaustive()
    }
}

impl Settings {
    /// Read `ctx`'s application's settings: migrate `server.toml`, build the registry,
    /// check the device file and the application's files, and read every value.
    pub(crate) fn load(ctx: &AppContext, app: Arc<dyn AppSettings>) -> Result<Settings> {
        Settings::load_with(ctx, app, SelectionFile::for_app(ctx))
    }

    /// [`load`](Self::load), with the selected workspace — and so the workspace scope's
    /// file — read from `selection`.
    pub(crate) fn load_with(
        ctx: &AppContext,
        app: Arc<dyn AppSettings>,
        selection: SelectionFile,
    ) -> Result<Settings> {
        let files = SettingsFiles::with_selection(ctx, selection)?;
        migrate(&files.config_dir)?;
        let registry = registry(ctx, &files, Arc::clone(&app))?;
        startup_check(&files, &*app)?;
        let values = read(&registry)?;
        let start = StartState::capture(&registry)?;
        Ok(Settings {
            inner: Arc::new(Inner {
                files,
                registry,
                start,
                values: RwLock::new(values),
                changed: watch::channel(0).0,
            }),
        })
    }

    /// Every key at its default, with no file read, migrated or checked: for the commands
    /// that must work whatever the files hold (`update`, `service`, `mcp`).
    ///
    /// The registry still points at the usual files, but nothing here opens them. An error
    /// only when the application's own definitions break the registry's rules.
    pub(crate) fn defaults(ctx: &AppContext, app: Arc<dyn AppSettings>) -> Result<Settings> {
        let config_dir = ctx
            .try_config_dir()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let files = SettingsFiles {
            selection: SelectionFile::at(config_dir.join(crate::selection::SELECTION_FILE)),
            config_dir,
            app_name: ctx.app_name,
        };
        let registry = registry(ctx, &files, app)?;
        let values = registry
            .schema()
            .into_iter()
            .filter(|def| def.kind != Kind::Secret)
            .filter_map(|def| def.default.map(|value| (def.key, value)))
            .collect();
        Ok(Settings {
            inner: Arc::new(Inner {
                files,
                registry,
                start: StartState::default(),
                values: RwLock::new(values),
                changed: watch::channel(0).0,
            }),
        })
    }

    /// The config directory's `config.toml`, where the device's settings are: for a message
    /// about them. `None` while the directory is unresolved.
    pub(crate) fn device_file(ctx: &AppContext) -> Option<PathBuf> {
        ctx.try_config_dir().map(|dir| dir.join(SERVER_CONFIG_FILE))
    }

    /// The effective value of `key`: `None` for a secret, an unset key or an unknown one.
    pub fn get(&self, key: &str) -> Option<Value> {
        self.inner
            .values
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    /// The effective value of `key` as `T`; `None` as for [`get`](Self::get), or when the
    /// value is of another kind.
    pub fn get_as<T: FromValue>(&self, key: &str) -> Option<T> {
        self.get(key).and_then(T::from_value)
    }

    /// `[net]` as this device sets it, and as the selected workspace announces it to every
    /// member (`None` with no workspace, or one that announces nothing).
    ///
    /// The two are read apart rather than resolved to one value: they are merged, a relay
    /// of either side being used (`sapphire_framework_net::relay::merge_relays`).
    #[cfg(any(feature = "p2p", test))]
    pub(crate) fn net_configs(
        &self,
    ) -> Result<(
        sapphire_framework_net::net::NetConfig,
        Option<sapphire_framework_net::net::NetConfig>,
    )> {
        let device = self.net_config(Scope::Device)?.unwrap_or_default();
        // No workspace selected, or one whose file cannot be read: nothing is announced.
        let announced = match self.net_config(Scope::Workspace) {
            Ok(announced) => announced,
            Err(err) => {
                tracing::debug!("no network settings from the workspace: {err}");
                None
            }
        };
        Ok((device, announced))
    }

    /// The `[net]` keys `scope`'s file holds, over the defaults; `None` when it holds none.
    #[cfg(any(feature = "p2p", test))]
    fn net_config(&self, scope: Scope) -> Result<Option<sapphire_framework_net::net::NetConfig>> {
        let entries = sapphire_framework_settings::list(&self.inner.registry, Some(scope), None)?;
        let mut net = sapphire_framework_net::net::NetConfig::default();
        let mut any = false;
        for entry in entries {
            let sapphire_framework_settings::EntryValue::Value(value) = entry.value else {
                continue;
            };
            match entry.key.as_str() {
                "net.discovery" => {
                    if let Some(on) = bool::from_value(value) {
                        net.discovery = on;
                        any = true;
                    }
                }
                "net.relays" => {
                    if let Some(relays) = Vec::<String>::from_value(value) {
                        net.relays = relays;
                        any = true;
                    }
                }
                "net.use_default_relays" => {
                    if let Some(on) = bool::from_value(value) {
                        net.use_default_relays = on;
                        any = true;
                    }
                }
                _ => {}
            }
        }
        Ok(any.then_some(net))
    }

    /// The value of the secret `key`, read from its owner-only file; `None` when unset.
    pub(crate) fn secret(&self, key: &str) -> Option<String> {
        let text = std::fs::read_to_string(self.inner.files.secret(key)).ok()?;
        let value = text.trim();
        (!value.is_empty()).then(|| value.to_owned())
    }

    /// Bumped whenever the effective value of a key that applies live changes: after a
    /// write, a change of the selected workspace, or a change to its `config.toml`.
    pub fn changed(&self) -> watch::Receiver<u64> {
        self.inner.changed.subscribe()
    }

    /// Read the files again after a write, a change of selection or a change to the
    /// workspace's file: live keys take their new values, and [`changed`](Self::changed)
    /// is bumped if any did; restart keys keep their start values. Synchronous, and holding
    /// its lock only while it swaps the values in, so any caller may run it.
    pub(crate) fn refresh(&self) -> Result<()> {
        let new = read(&self.inner.registry)?;
        let mut values = self.inner.values.write().unwrap_or_else(|e| e.into_inner());
        let mut any = false;
        for def in self.inner.registry.schema() {
            if def.apply != Apply::Live || values.get(&def.key) == new.get(&def.key) {
                continue;
            }
            any = true;
            match new.get(&def.key) {
                Some(value) => values.insert(def.key, value.clone()),
                None => values.remove(&def.key),
            };
        }
        drop(values);
        if any {
            self.inner.changed.send_modify(|n| *n = n.wrapping_add(1));
        }
        Ok(())
    }

    /// The registry the server reads and writes through.
    pub(crate) fn registry(&self) -> &Registry {
        &self.inner.registry
    }

    /// The restart keys' values at start, to tell which writes wait for a restart.
    pub(crate) fn start(&self) -> &StartState {
        &self.inner.start
    }
}

/// The checks a server runs on the files as they are before it starts: the device file's
/// framework part and the application's `validate`.
fn startup_check(files: &SettingsFiles, app: &dyn AppSettings) -> Result<()> {
    let mut errors = Vec::new();
    for result in [
        check_device_file(files, &Staged::default(), &app.http_endpoints()),
        app.validate(&files.app_files(), &Staged::default()),
    ] {
        if let Err(e) = result {
            errors.extend(e);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(sapphire_framework_settings::Error::Rejected(errors).into())
    }
}

/// `ctx`'s registry, `server.toml` migrated, with the outcome of the checks a starting
/// server runs kept apart rather than failing: for the offline `config`, which must be able
/// to repair a file those checks refuse. A write still goes through the owners' checks of
/// the edited files.
pub(crate) fn open_unchecked(
    ctx: &AppContext,
    app: Arc<dyn AppSettings>,
) -> Result<(Registry, Result<()>)> {
    let files = SettingsFiles::with_selection(ctx, SelectionFile::for_app(ctx))?;
    migrate(&files.config_dir)?;
    let registry = registry(ctx, &files, Arc::clone(&app))?;
    let checked = startup_check(&files, &*app);
    Ok((registry, checked))
}

/// Every key's effective value, secrets and unset keys left out.
fn read(registry: &Registry) -> Result<BTreeMap<String, Value>> {
    Ok(sapphire_framework_settings::list(registry, None, None)?
        .into_iter()
        .filter_map(|entry| match entry.value {
            sapphire_framework_settings::EntryValue::Value(value) => Some((entry.key, value)),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ServerConfig;
    use crate::selection::Selection;
    use sapphire_framework_settings::{Op, apply};
    use sapphire_workspace::AppContext;
    use std::path::Path;
    use std::sync::Arc;

    const APP: &str = "settingstest";

    /// A context of its own for each test, its config directory in `tmp`.
    fn context(tmp: &Path) -> AppContext {
        let ctx = AppContext::new(APP);
        let dir = tmp.join("config");
        std::fs::create_dir_all(&dir).unwrap();
        ctx.set_config_dir(dir);
        ctx
    }

    struct TestApp(Vec<SettingDef>);

    impl AppSettings for TestApp {
        fn defs(&self) -> Vec<SettingDef> {
            self.0.clone()
        }
    }

    fn app_def(key: &str, kind: Kind, scopes: Vec<Scope>, apply: Apply) -> SettingDef {
        SettingDef {
            key: key.into(),
            kind,
            scopes,
            overridable: false,
            apply,
            default: None,
            section: "Test".into(),
            doc: "test".into(),
            // Left as the default on purpose: the framework marks the app's defs.
            process: Process::Bridge,
        }
    }

    fn one(def: SettingDef) -> Arc<dyn AppSettings> {
        Arc::new(TestApp(vec![def]))
    }

    /// An application with top-level names of its own.
    struct Named(&'static [&'static str], Vec<SettingDef>);

    impl AppSettings for Named {
        fn defs(&self) -> Vec<SettingDef> {
            self.1.clone()
        }

        fn names(&self) -> &[&str] {
            self.0
        }
    }

    fn set(key: &str, value: Value) -> Op {
        Op::Set {
            key: key.into(),
            value,
        }
    }

    fn select(ctx: &AppContext, root: &Path) {
        std::fs::create_dir_all(root).unwrap();
        SelectionFile::for_app(ctx)
            .save(&Selection {
                root: root.to_path_buf(),
                sync: false,
            })
            .unwrap();
    }

    #[test]
    fn server_toml_becomes_config_toml() {
        let tmp = tempfile::tempdir().unwrap();
        let text = "# mine\n[update]\ncheck = false\n";
        std::fs::write(tmp.path().join("server.toml"), text).unwrap();
        migrate(tmp.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("config.toml")).unwrap(),
            text
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("server.toml.v1")).unwrap(),
            text
        );
        assert!(!tmp.path().join("server.toml").exists());
        // Once done, it is done.
        migrate(tmp.path()).unwrap();
        assert!(!tmp.path().join("server.toml").exists());
    }

    /// Every log line `f` writes, at any level.
    fn logged(f: impl FnOnce()) -> String {
        use std::sync::Mutex;
        #[derive(Clone, Default)]
        struct Captured(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Captured {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        tracing::subscriber::with_default(subscriber, f);
        String::from_utf8(captured.0.lock().unwrap().clone()).unwrap()
    }

    #[test]
    fn server_toml_merges_into_an_existing_config_toml() {
        let tmp = tempfile::tempdir().unwrap();
        let old = "# old\n[update]\ncheck = false\n\n[http.mcp]\n# mine\nenabled = true\n";
        std::fs::write(tmp.path().join("server.toml"), old).unwrap();
        let app =
            "# the app's own\nsync_interval_minutes = 5\n\n[anthropic]\napi_key = \"x\" # keep\n";
        std::fs::write(tmp.path().join("config.toml"), app).unwrap();
        let log = logged(|| migrate(tmp.path()).unwrap());
        let merged = std::fs::read_to_string(tmp.path().join("config.toml")).unwrap();
        assert!(merged.starts_with(app), "{merged}");
        let table: toml::Table = merged.parse().unwrap();
        assert_eq!(table["update"]["check"].as_bool(), Some(false));
        assert_eq!(table["http"]["mcp"]["enabled"].as_bool(), Some(true));
        assert_eq!(table["anthropic"]["api_key"].as_str(), Some("x"));
        assert!(merged.contains("# mine"), "{merged}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("server.toml.v1")).unwrap(),
            old
        );
        assert!(!tmp.path().join("server.toml").exists());
        assert!(!log.contains("WARN"), "{log}");
        // Once done, it is done.
        migrate(tmp.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("config.toml")).unwrap(),
            merged
        );
    }

    #[test]
    fn a_key_config_toml_already_has_wins_with_a_warning() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("server.toml"),
            "[update]\ncheck = false\n[http]\nlisten = \"10.9.8.7:1\"\n",
        )
        .unwrap();
        std::fs::write(tmp.path().join("config.toml"), "[update]\ncheck = true\n").unwrap();
        let log = logged(|| migrate(tmp.path()).unwrap());
        let table: toml::Table = std::fs::read_to_string(tmp.path().join("config.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(table["update"]["check"].as_bool(), Some(true));
        assert_eq!(table["http"]["listen"].as_str(), Some("10.9.8.7:1"));
        assert!(
            log.contains("WARN") && log.contains("update.check"),
            "{log}"
        );
        // The key, never the value.
        assert!(!log.contains("false"), "{log}");
        assert!(tmp.path().join("server.toml.v1").exists());
        assert!(!tmp.path().join("server.toml").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_merge_keeps_config_tomls_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("server.toml"), "[update]\ncheck = false\n").unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "[anthropic]\napi_key = \"x\"\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        migrate(tmp.path()).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn the_apps_own_tables_are_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(
            ctx.config_dir().join("config.toml"),
            "sync_interval_minutes = 5\n\n[anthropic]\napi_key = \"x\"\n\n\
             [workspace]\ndefault = \"a\"\n\n[sync]\nwhatever = true\n\n\
             [retrieve]\nk = 1\n\n[cache]\ndir = \"/c\"\n",
        )
        .unwrap();
        let settings = Settings::load(&ctx, Arc::new(())).unwrap();
        assert_eq!(settings.get_as::<bool>("update.check"), Some(true));
    }

    #[test]
    fn a_framework_write_keeps_the_apps_own_tables_byte_for_byte() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let path = ctx.config_dir().join("config.toml");
        let before = "# sapphire-agent\nsync_interval_minutes = 5 # minutes\n\n\
                      [anthropic]\n# the key\napi_key = \"x\"\n\n\
                      [http]\n# where\nlisten = \"127.0.0.1:1\"\n\n\
                      [matrix]\nhomeserver = \"https://m\" # mine\n";
        std::fs::write(&path, before).unwrap();
        let settings = Settings::load(&ctx, Arc::new(())).unwrap();
        apply(
            settings.registry(),
            None,
            vec![set("http.listen", Value::String("127.0.0.1:2".into()))],
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before.replace("127.0.0.1:1", "127.0.0.1:2")
        );
    }

    #[test]
    fn an_unknown_key_under_http_or_update_is_still_an_error() {
        for text in ["[http]\nlisn = 1\n", "[update]\nchekc = true\n"] {
            let tmp = tempfile::tempdir().unwrap();
            let ctx = context(tmp.path());
            std::fs::write(ctx.config_dir().join("config.toml"), text).unwrap();
            assert!(Settings::load(&ctx, Arc::new(())).is_err(), "{text}");
        }
    }

    #[test]
    fn a_missing_server_toml_migrates_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        migrate(tmp.path()).unwrap();
        assert!(!tmp.path().join("config.toml").exists());
    }

    #[test]
    fn the_old_mcp_table_still_says_where_it_went() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(ctx.config_dir().join("server.toml"), "[mcp]\nhttp = true\n").unwrap();
        let err = Settings::load(&ctx, Arc::new(()))
            .err()
            .unwrap()
            .to_string();
        assert!(
            err.contains("[mcp] http moved to [http.mcp] enabled"),
            "{err}"
        );
        assert!(
            err.contains(&ctx.config_dir().join("config.toml").display().to_string()),
            "{err}"
        );
    }

    #[test]
    fn server_config_comes_from_the_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(
            ctx.config_dir().join("config.toml"),
            "[http]\nlisten = \"127.0.0.1:9000\"\nallowed_hosts = [\"box.example\"]\n\n\
             [http.mcp]\nenabled = true\n\n[update]\ncheck = false\n",
        )
        .unwrap();
        let settings = Settings::load(&ctx, Arc::new(())).unwrap();
        let config = ServerConfig::from_settings(&settings).unwrap();
        assert_eq!(config.http.listen, Some("127.0.0.1:9000".parse().unwrap()));
        assert_eq!(config.http.allowed_hosts, vec!["box.example".to_owned()]);
        assert!(config.http.mcp.enabled);
        assert!(!config.http.metrics.enabled);
        assert!(!config.update.check);
    }

    #[test]
    fn a_misspelt_framework_setting_is_an_error_not_a_default() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(
            ctx.config_dir().join("config.toml"),
            "[http.mcp]\nenabeld = true\n",
        )
        .unwrap();
        let err = Settings::load(&ctx, Arc::new(()))
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("http.mcp.enabeld"), "{err}");
    }

    #[test]
    fn a_framework_value_of_the_wrong_kind_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(
            ctx.config_dir().join("config.toml"),
            "[http]\nlisten = \"nowhere\"\n",
        )
        .unwrap();
        let err = Settings::load(&ctx, Arc::new(()))
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("http.listen"), "{err}");
    }

    #[test]
    fn an_app_key_outside_its_name_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let def = app_def("other.x", Kind::Bool, vec![Scope::Device], Apply::Live);
        let err = registry(&ctx, &files, one(def)).err().unwrap();
        assert!(
            matches!(&err, sapphire_framework_settings::Error::InvalidDef { key, .. } if key == "other.x"),
            "{err}"
        );
    }

    #[test]
    fn an_app_key_in_the_workgroup_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        for scopes in [
            vec![Scope::Workgroup],
            vec![Scope::Workspace, Scope::Workgroup],
        ] {
            let def = app_def("settingstest.x", Kind::Bool, scopes, Apply::Live);
            let err = registry(&ctx, &files, one(def)).err().unwrap();
            assert!(
                matches!(&err, sapphire_framework_settings::Error::InvalidDef { key, .. } if key == "settingstest.x"),
                "{err}"
            );
        }
    }

    #[test]
    fn an_app_key_named_http_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let def = app_def("http.port", Kind::Bool, vec![Scope::Device], Apply::Live);
        assert!(registry(&ctx, &files, one(def)).is_err());
    }

    #[test]
    fn an_app_key_under_a_declared_name_is_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let defs = vec![
            app_def(
                "anthropic.model",
                Kind::String { non_empty: true },
                vec![Scope::Device],
                Apply::Live,
            ),
            app_def(
                "day_boundary_hour",
                Kind::Int { min: 0, max: 23 },
                vec![Scope::Device],
                Apply::Live,
            ),
            app_def(
                "settingstest.x",
                Kind::Bool,
                vec![Scope::Device],
                Apply::Live,
            ),
        ];
        let app = Arc::new(Named(&["anthropic", "day_boundary_hour"], defs));
        assert!(registry(&ctx, &files, app).is_ok());
    }

    #[test]
    fn an_app_key_outside_its_names_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let def = app_def("openai.model", Kind::Bool, vec![Scope::Device], Apply::Live);
        let app = Arc::new(Named(&["anthropic"], vec![def]));
        let err = registry(&ctx, &files, app).err().unwrap().to_string();
        assert!(err.contains("openai.model"), "{err}");
    }

    #[test]
    fn a_declared_name_the_framework_keeps_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        for name in ["http", "sync", "workspace", "embed", "net", "", "a.b"] {
            let names: &'static [&'static str] = Box::leak(Box::new([name]));
            let app = Arc::new(Named(names, Vec::new()));
            assert!(registry(&ctx, &files, app).is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_top_level_table_and_key_are_written_and_read() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let defs = vec![
            app_def(
                "anthropic.model",
                Kind::String { non_empty: true },
                vec![Scope::Device],
                Apply::Live,
            ),
            app_def(
                "day_boundary_hour",
                Kind::Int { min: 0, max: 23 },
                vec![Scope::Device],
                Apply::Live,
            ),
        ];
        let app = Arc::new(Named(&["anthropic", "day_boundary_hour"], defs));
        let settings = Settings::load(&ctx, app).unwrap();
        apply(
            settings.registry(),
            None,
            vec![
                set("anthropic.model", Value::String("m".into())),
                set("day_boundary_hour", Value::Int(4)),
            ],
        )
        .unwrap();
        settings.refresh().unwrap();
        assert_eq!(
            settings.get("anthropic.model"),
            Some(Value::String("m".into()))
        );
        assert_eq!(settings.get("day_boundary_hour"), Some(Value::Int(4)));
        let text = std::fs::read_to_string(tmp.path().join("config").join("config.toml")).unwrap();
        assert!(text.contains("[anthropic]"), "{text}");
        assert!(text.contains("day_boundary_hour = 4"), "{text}");
    }

    /// An application with HTTP endpoints and no other settings.
    struct Endpoints(Vec<HttpEndpoint>);

    impl AppSettings for Endpoints {
        fn defs(&self) -> Vec<SettingDef> {
            Vec::new()
        }

        fn http_endpoints(&self) -> Vec<HttpEndpoint> {
            self.0.clone()
        }
    }

    fn endpoints(names: &[&str]) -> Arc<dyn AppSettings> {
        Arc::new(Endpoints(
            names
                .iter()
                .map(|n| HttpEndpoint::new(*n, format!("Serve {n}")))
                .collect(),
        ))
    }

    /// Whether `key` is one of the endpoint's or the embedder's.
    fn is_node(key: &str) -> bool {
        NODE_NAMES.contains(&key.split('.').next().unwrap())
    }

    #[test]
    fn the_endpoint_reads_the_devices_net_and_the_workspaces_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let root = tmp.path().join("notes");
        let marker = root.join(format!(".{}", ctx.app_name));
        std::fs::create_dir_all(&marker).unwrap();
        std::fs::create_dir_all(files.device().parent().unwrap()).unwrap();
        std::fs::write(
            files.device(),
            "[net]\ndiscovery = false\nrelays = [\"https://a.example/\"]\n",
        )
        .unwrap();

        // No workspace: nothing is announced.
        let settings = Settings::load(&ctx, Arc::new(())).unwrap();
        let (device, announced) = settings.net_configs().unwrap();
        assert!(!device.discovery);
        assert_eq!(device.relays, vec!["https://a.example/".to_owned()]);
        assert!(device.use_default_relays);
        assert!(announced.is_none());

        // A workspace announces its relays to every member.
        SelectionFile::for_app(&ctx)
            .save(&crate::selection::Selection { root, sync: false })
            .unwrap();
        std::fs::write(
            marker.join("config.toml"),
            "[net]\nrelays = [\"https://b.example/\"]\nuse_default_relays = false\n",
        )
        .unwrap();
        let (_, announced) = settings.net_configs().unwrap();
        let announced = announced.expect("announced");
        assert_eq!(announced.relays, vec!["https://b.example/".to_owned()]);
        assert!(!announced.use_default_relays);
    }

    #[test]
    fn an_endpoint_gets_a_switch_among_the_framework_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let reg = registry(&ctx, &files, endpoints(&["acp"])).unwrap();
        let schema = reg.schema();
        let keys: Vec<_> = schema
            .iter()
            .map(|d| d.key.as_str())
            .filter(|k| !is_node(k))
            .collect();
        assert_eq!(
            keys,
            vec![
                "http.listen",
                "http.allowed_hosts",
                "http.mcp.enabled",
                "http.metrics.enabled",
                "http.acp.enabled",
                "update.check",
            ]
        );
        let (def, _) = reg.def("http.acp.enabled").unwrap();
        assert_eq!(def.default, Some(Value::Bool(false)));
        assert_eq!(def.doc, "Serve acp");
        assert_eq!(def.section, "Server");
    }

    #[test]
    fn an_endpoint_named_badly_or_twice_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        for names in [
            &["mcp"][..],
            &["listen"],
            &["allowed_hosts"],
            &["metrics"],
            &[""],
            &["a.b"],
            &["A"],
            &["a/b"],
            &["acp", "acp"],
        ] {
            assert!(
                registry(&ctx, &files, endpoints(names)).is_err(),
                "{names:?}"
            );
        }
    }

    #[test]
    fn the_device_file_takes_a_declared_endpoints_switch_only() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let file = tmp.path().join("config").join("config.toml");
        std::fs::write(&file, "[http.acp]\nenabled = true\n").unwrap();
        let settings = Settings::load(&ctx, endpoints(&["acp"])).unwrap();
        let config = ServerConfig::from_settings(&settings).unwrap();
        assert_eq!(config.http.endpoints, ["acp".to_owned()].into());

        let err = Settings::load(&ctx, endpoints(&[]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("http.acp.enabled"), "{err}");
    }

    #[test]
    fn every_def_is_the_app_servers() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let def = app_def(
            "settingstest.x",
            Kind::Bool,
            vec![Scope::Device],
            Apply::Live,
        );
        let reg = registry(&ctx, &files, one(def)).unwrap();
        let schema = reg.schema();
        assert_eq!(
            schema
                .iter()
                .map(|d| d.key.as_str())
                .filter(|k| !is_node(k))
                .collect::<Vec<_>>(),
            vec![
                "http.listen",
                "http.allowed_hosts",
                "http.mcp.enabled",
                "http.metrics.enabled",
                "update.check",
                "settingstest.x",
            ]
        );
        assert!(schema.iter().all(|d| d.process == Process::App));
    }

    #[test]
    fn the_workspace_scope_follows_the_selection() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let def = app_def(
            "settingstest.note",
            Kind::String { non_empty: false },
            vec![Scope::Workspace],
            Apply::Live,
        );
        let settings = Settings::load(&ctx, one(def)).unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        let file = |root: &Path| root.join(format!(".{APP}")).join("config.toml");

        select(&ctx, &a);
        apply(
            settings.registry(),
            None,
            vec![set("settingstest.note", Value::String("first".into()))],
        )
        .unwrap();
        select(&ctx, &b);
        apply(
            settings.registry(),
            None,
            vec![set("settingstest.note", Value::String("second".into()))],
        )
        .unwrap();

        let a_text = std::fs::read_to_string(file(&a)).unwrap();
        let b_text = std::fs::read_to_string(file(&b)).unwrap();
        assert!(
            a_text.contains("first") && !a_text.contains("second"),
            "{a_text}"
        );
        assert!(b_text.contains("second"), "{b_text}");
    }

    #[test]
    fn no_selection_means_no_workspace_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let files = SettingsFiles::for_app(&ctx).unwrap();
        let err = files.workspace().unwrap_err().to_string();
        assert_eq!(err, "no workspace is selected");

        let def = app_def(
            "settingstest.note",
            Kind::String { non_empty: false },
            vec![Scope::Workspace],
            Apply::Live,
        );
        let settings = Settings::load(&ctx, one(def)).unwrap();
        // Reading falls back to the default; writing says why it cannot.
        assert_eq!(settings.get("settingstest.note"), None);
        let err = apply(
            settings.registry(),
            None,
            vec![set("settingstest.note", Value::String("x".into()))],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("no workspace is selected"), "{err}");
    }

    #[test]
    fn a_live_change_fires_changed_and_a_restart_change_does_not() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let app = TestApp(vec![
            app_def(
                "settingstest.live",
                Kind::Int { min: 0, max: 10 },
                vec![Scope::Device],
                Apply::Live,
            ),
            app_def(
                "settingstest.slow",
                Kind::Int { min: 0, max: 10 },
                vec![Scope::Device],
                Apply::Restart,
            ),
        ]);
        let settings = Settings::load(&ctx, Arc::new(app)).unwrap();
        let mut changed = settings.changed();

        apply(
            settings.registry(),
            None,
            vec![set("settingstest.slow", Value::Int(3))],
        )
        .unwrap();
        settings.refresh().unwrap();
        assert!(!changed.has_changed().unwrap());
        assert_eq!(
            settings.get("settingstest.slow"),
            None,
            "kept until restart"
        );

        apply(
            settings.registry(),
            None,
            vec![set("settingstest.live", Value::Int(4))],
        )
        .unwrap();
        settings.refresh().unwrap();
        assert!(changed.has_changed().unwrap());
        changed.mark_unchanged();
        assert_eq!(settings.get_as::<i64>("settingstest.live"), Some(4));
        // A clone is the same handle.
        assert_eq!(
            settings.clone().get("settingstest.live"),
            Some(Value::Int(4))
        );

        // Nothing changed, nothing announced.
        settings.refresh().unwrap();
        assert!(!changed.has_changed().unwrap());
    }

    /// `settingstest.a` needs `settingstest.b`: a cross-key rule over the device file.
    struct Paired;

    impl AppSettings for Paired {
        fn defs(&self) -> Vec<SettingDef> {
            ["settingstest.a", "settingstest.b"]
                .map(|key| app_def(key, Kind::Bool, vec![Scope::Device], Apply::Live))
                .into()
        }

        fn validate(
            &self,
            files: &AppFiles,
            staged: &Staged,
        ) -> std::result::Result<(), Vec<FieldError>> {
            assert_eq!(files.workspace(), None, "no workspace is selected");
            let text = staged.read(files.device()).unwrap().unwrap_or_default();
            let table: toml::Table = text.parse().unwrap();
            let has = |k: &str| table.get("settingstest").and_then(|t| t.get(k)).is_some();
            if has("a") && !has("b") {
                return Err(vec![FieldError {
                    key: Some("settingstest.a".into()),
                    file: Some(files.device().to_path_buf()),
                    message: "needs settingstest.b".into(),
                }]);
            }
            Ok(())
        }
    }

    #[test]
    fn an_apps_validate_sees_the_files_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let settings = Settings::load(&ctx, Arc::new(Paired)).unwrap();
        let reg = settings.registry();

        let err = apply(reg, None, vec![set("settingstest.a", Value::Bool(true))])
            .unwrap_err()
            .to_string();
        assert!(err.contains("needs settingstest.b"), "{err}");
        assert!(!ctx.config_dir().join("config.toml").exists());

        apply(reg, None, vec![set("settingstest.b", Value::Bool(true))]).unwrap();
        // `b` is read from the file on disk, untouched by this batch.
        apply(reg, None, vec![set("settingstest.a", Value::Bool(true))]).unwrap();
        let err = apply(
            reg,
            None,
            vec![Op::Unset {
                key: "settingstest.b".into(),
            }],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("needs settingstest.b"), "{err}");
    }

    #[test]
    fn an_unparsable_config_names_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let path = ctx.config_dir().join("config.toml");
        std::fs::write(&path, "this is = = not toml").unwrap();
        let err = Settings::load(&ctx, Arc::new(()))
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains(&path.display().to_string()), "{err}");
    }

    #[test]
    fn an_unparsable_config_is_never_quoted() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(
            ctx.config_dir().join("config.toml"),
            "[anthropic]\napi_key = \"hunter2\" x\n",
        )
        .unwrap();
        let err = Settings::load(&ctx, Arc::new(()))
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("line 2"), "{err}");
        assert!(!err.contains("hunter2"), "{err}");
        // Merging `server.toml` into it says no more.
        std::fs::write(
            ctx.config_dir().join("server.toml"),
            "[update]\ncheck = false\n",
        )
        .unwrap();
        let err = migrate(ctx.config_dir()).unwrap_err().to_string();
        assert!(err.contains("line 2") && !err.contains("hunter2"), "{err}");
    }

    #[test]
    fn a_secret_is_never_read_back_and_lives_under_secrets() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        let def = app_def(
            "settingstest.token",
            Kind::Secret,
            vec![Scope::Device],
            Apply::Live,
        );
        let settings = Settings::load(&ctx, one(def)).unwrap();
        apply(
            settings.registry(),
            None,
            vec![set("settingstest.token", Value::String("hunter2".into()))],
        )
        .unwrap();
        let path = ctx.config_dir().join("secrets").join("settingstest.token");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hunter2");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        settings.refresh().unwrap();
        assert_eq!(settings.get("settingstest.token"), None);
    }

    #[test]
    fn values_convert_to_their_rust_types() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = context(tmp.path());
        std::fs::write(
            ctx.config_dir().join("config.toml"),
            "[http]\nallowed_hosts = [\"a\", \"b\"]\n",
        )
        .unwrap();
        let settings = Settings::load(&ctx, Arc::new(())).unwrap();
        assert_eq!(settings.get_as::<bool>("update.check"), Some(true));
        assert_eq!(
            settings.get_as::<Vec<String>>("http.allowed_hosts"),
            Some(vec!["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(
            settings.get_as::<String>("update.check"),
            None,
            "wrong type"
        );
        assert_eq!(settings.get_as::<i64>("http.listen"), None, "unset");
        assert_eq!(settings.get("no.such.key"), None);
    }
}
