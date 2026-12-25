use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use corundum_framework_platform::dirs;

use crate::app_dirs::{AppKind, app_dir_env_var, migrate_keys_to_data, unsplit_app_dir};
use crate::workspace::path_uuid;

/// The cache's folder in the app's directory where the cache shares its root with the data
/// (Windows), as corundum-framework-platform's `AppDirs::cache` has it.
const WINDOWS_CACHE_DIR: &str = "cache";

/// The folder in the app's data directory that holds its workspaces on this host
/// (`<data_dir>/workspaces`).
pub const WORKSPACES_DIR: &str = "workspaces";

/// The folder name, under [`WORKSPACES_DIR`], of the workspace a fresh install creates
/// when nobody names a place for it.
pub const DEFAULT_WORKSPACE_NAME: &str = "default";

/// Where `app_name`'s workspace goes when nobody names a place for it:
/// `<data_dir>/workspaces/default`, the data directory resolved the way
/// [`AppContext::init`] resolves it (the `SAPPHIRE_<APP>_DATA_DIR` override, else the
/// platform's).
///
/// For a process that never initialises an [`AppContext`] of its own — a CLI command that
/// only talks to the app's server; an initialised context has
/// [`AppContext::default_workspace_dir`]. It reads the environment and creates nothing.
pub fn default_workspace_dir(app_name: &str) -> PathBuf {
    workspaces_dir(app_name).join(DEFAULT_WORKSPACE_NAME)
}

/// The folder that holds `app_name`'s workspaces on this host, `<data_dir>/workspaces`,
/// resolved without a context as [`default_workspace_dir`] is. An initialised context has
/// [`AppContext::workspaces_dir`].
pub fn workspaces_dir(app_name: &str) -> PathBuf {
    category_root(app_name, "data", dirs::data_dir())
        .join(app_name)
        .join(WORKSPACES_DIR)
}

/// Resolve one category's platform root for `app_name`: the category's env override
/// (`SAPPHIRE_<APP-UPPER>_<CATEGORY>_DIR`, which replaces the platform root only) or
/// `platform_root`, falling back to [`std::env::temp_dir`] when neither is available.
fn category_root(app_name: &str, category: &str, platform_root: Option<PathBuf>) -> PathBuf {
    std::env::var(app_dir_env_var(app_name, category))
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| {
            let p = PathBuf::from(v);
            p.clone().canonicalize().unwrap_or(p)
        })
        .or(platform_root)
        .unwrap_or_else(std::env::temp_dir)
}

/// The longest protocol prefix: what keeps `<prefix>/hello/1` within an ALPN's 255 bytes.
pub const MAX_PROTOCOL_PREFIX: usize = 255 - "/hello/1".len();

/// Application-wide context shared across all [`Workspace`](crate::Workspace) instances.
///
/// Holds the `app_name` (used for the marker directory) and the cache / data /
/// config directories.
///
/// [`init`](Self::init) is the single startup entry point that fills them: it
/// resolves the three platform roots with the `dirs` crate (re-exported by the
/// framework facade for apps), applies each category's
/// `SAPPHIRE_<APP-UPPER>_<CATEGORY>_DIR` env override (an env var replaces the
/// *platform root* only — the path is simply `<platform-root>/<app_name>`),
/// and applies the one-shot migrations of [`crate::app_dirs`] — first writer
/// wins, as with [`set_cache_dir`](Self::set_cache_dir).
///
/// # Usage
///
/// Declare a `static` instance in your application crate, then initialise the
/// directories once at startup before opening any workspace:
///
/// ```rust,ignore
/// use sapphire_workspace::{AppContext, AppKind};
///
/// pub static MY_CTX: AppContext = AppContext::new("my-app");
///
/// fn main() {
///     MY_CTX.init(AppKind::Server);
///     // … run app …
/// }
/// ```
pub struct AppContext {
    /// Application name without a leading dot.  Controls the marker
    /// directory: `{root}/.{app_name}/`.  Shared across all binaries
    /// (CLI, GUI, etc.) that read/write the same workspace format.
    pub app_name: &'static str,
    /// When `true`, file-operation methods on [`WorkspaceState`](crate::WorkspaceState)
    /// accept paths outside the workspace root (absolute paths or relative
    /// paths that traverse above the root).  External files are accessed via
    /// plain `std::fs` operations without updating the retrieve index.
    ///
    /// Default: `false` — any path that resolves outside the workspace root
    /// returns [`Error::PathEscapesWorkspace`](crate::Error::PathEscapesWorkspace).
    allow_external_paths: bool,
    /// The prefix of this app's sync ALPNs, when it is not [`app_name`](Self::app_name):
    /// see [`protocol_prefix`](Self::protocol_prefix).
    protocol_prefix: Option<&'static str>,
    /// App-specific cache directory (resolved by [`init`](Self::init) or set
    /// via [`set_cache_dir`](Self::set_cache_dir)).
    cache_dir: OnceLock<PathBuf>,
    /// App-specific persistent data directory (resolved by [`init`](Self::init)
    /// or set via [`set_data_dir`](Self::set_data_dir)).
    data_dir: OnceLock<PathBuf>,
    /// App-specific config directory (resolved by [`init`](Self::init) or set
    /// via [`set_config_dir`](Self::set_config_dir)).
    config_dir: OnceLock<PathBuf>,
}

impl AppContext {
    /// Create a new context.  This is `const` so it can be used in `static`
    /// initialisers.
    pub const fn new(app_name: &'static str) -> Self {
        Self {
            app_name,
            allow_external_paths: false,
            protocol_prefix: None,
            cache_dir: OnceLock::new(),
            data_dir: OnceLock::new(),
            config_dir: OnceLock::new(),
        }
    }

    /// Initialise the cache, data and config directories from the platform
    /// defaults (corundum-framework-platform's `dirs::cache_dir` / `dirs::data_dir` /
    /// `dirs::config_dir`: the `dirs` crate's on the desktops, the sandbox's on a phone,
    /// each falling back to [`std::env::temp_dir`] when unavailable), applying
    /// each category's env override and the one-shot migrations described in
    /// [`crate::app_dirs`], and store all three (first writer wins, as with
    /// [`set_cache_dir`](Self::set_cache_dir)).
    ///
    /// Each category's env var (`SAPPHIRE_<APP-UPPER>_CACHE_DIR`, `..._DATA_DIR`,
    /// `..._CONFIG_DIR` — see [`app_dir_env_var`](crate::app_dirs::app_dir_env_var))
    /// replaces the *platform root* only; the path is always
    /// `<platform-root>/<app_name>`, with no per-kind layer.
    ///
    /// Two migrations run, both best-effort — a failure is logged, never fatal
    /// at startup:
    ///
    /// - the secrets migration (`keys.toml` from the cache tree into the data
    ///   tree, once per workspace — see
    ///   [`migrate_keys_to_data`](crate::app_dirs::migrate_keys_to_data)),
    ///   which reads the pre-#129 per-kind layout, so it runs first;
    /// - the unsplit migration (`<app>/<kind>/…` moves back up to `<app>/…` —
    ///   see [`unsplit_app_dir`](crate::app_dirs::unsplit_app_dir)).
    ///
    /// `kind` no longer steers anything: the secrets migration covers every
    /// kind (#276), and it never appears in a resolved path. It stays in
    /// the signature so existing callers compile unchanged.
    ///
    /// On Windows the directory first moves from Roaming to Local
    /// ([`sapphire_ipc::roaming`], #365). When that fails, this process must not touch its
    /// settings or data, so `init` reports it and exits; [`try_init`](Self::try_init)
    /// returns it instead.
    pub fn init(&self, kind: AppKind) {
        if let Err(err) = self.try_init(kind) {
            eprintln!(
                "{}: could not move its settings and data out of Roaming: {err}. \
                 Close its other windows and processes, then start it again.",
                self.app_name
            );
            std::process::exit(1);
        }
    }

    /// [`init`](Self::init), returning the error of the move from Roaming instead of
    /// exiting on it. On an error nothing is initialised, and the caller must not read or
    /// write the app's settings or data in this run.
    pub fn try_init(&self, _kind: AppKind) -> std::io::Result<()> {
        let overridden = |category| {
            std::env::var_os(app_dir_env_var(self.app_name, category))
                .is_some_and(|v| !v.is_empty())
        };
        // Only the platform's own directories moved from Roaming; an override names others.
        if !overridden("data") && !overridden("config") {
            let old_cache = (!overridden("cache")).then_some(WINDOWS_CACHE_DIR);
            sapphire_ipc::roaming::migrate(self.app_name, old_cache, &[])?;
        }

        let cache_root = self.category_root("cache", dirs::cache_dir());
        let data_root = self.category_root("data", dirs::data_dir());
        let data_app = data_root.join(self.app_name);
        // On Windows the three roots are one (`%LOCALAPPDATA%`), as corundum's are: the
        // cache keeps to a folder of its own there, whose workspace directories would
        // otherwise be the data's.
        let cache_app = if cache_root == data_root {
            data_app.join(WINDOWS_CACHE_DIR)
        } else {
            cache_root.join(self.app_name)
        };
        let config_app = self
            .category_root("config", dirs::config_dir())
            .join(self.app_name);

        // Secrets first, while the cache tree is still in the per-kind layout
        // the unsplit migration is about to undo: keys.toml moves from
        // `<app>/<kind>/<uuid>/` in the cache tree into the data tree. Under
        // #129 the per-kind directories already existed by the time this ran;
        // the data tree's is recreated here only when the cache tree still has
        // one to migrate from (and the unsplit pass below removes it again
        // when nothing is moved into it).
        // Every kind is prepared, not just the caller's: a desktop-era
        // `<app>/desktop/<uuid>/keys.toml` must migrate even when the
        // server initialises first (#276).
        for kind in [AppKind::Server, AppKind::Desktop, AppKind::Cli] {
            if cache_app.join(kind.as_str()).is_dir() {
                let data_kind = data_app.join(kind.as_str());
                if let Err(err) = std::fs::create_dir_all(&data_kind) {
                    tracing::warn!(
                        "could not prepare the data directory {}: {err}",
                        data_kind.display()
                    );
                }
            }
        }
        if let Err(err) = migrate_keys_to_data(&cache_app, &data_app) {
            tracing::warn!("keys.toml cache-to-data migration failed: {err}");
        }

        // Undo the per-kind layout (#129): `<app>/<kind>/…` moves back up to
        // `<app>/…`, idempotently and without deleting anything.
        for (category, app_dir) in [
            ("cache", cache_app.as_path()),
            ("data", data_app.as_path()),
            ("config", config_app.as_path()),
        ] {
            if let Err(err) = unsplit_app_dir(app_dir) {
                tracing::warn!(
                    "could not prepare the {} directory {}: {err}",
                    category,
                    app_dir.display()
                );
            }
        }

        self.set_cache_dir(cache_app);
        self.set_data_dir(data_app);
        self.set_config_dir(config_app);

        // The process prints through the framework's subscriber from here on
        // (see [`crate::logging`]): first writer wins there too, so a second
        // `init` — or a context initialised after this one already installed
        // the subscriber — changes nothing.
        crate::logging::install_console(self.app_name);
        Ok(())
    }

    /// Resolve one category's platform root: the category's env override
    /// (`SAPPHIRE_<APP-UPPER>_<CATEGORY>_DIR`, which replaces the platform
    /// root only) or the platform default, falling back to
    /// [`std::env::temp_dir`] when neither is available.
    fn category_root(&self, category: &str, platform_root: Option<PathBuf>) -> PathBuf {
        category_root(self.app_name, category, platform_root)
    }

    /// Allow file operations on paths outside the workspace root.
    ///
    /// When enabled, [`WorkspaceState`](crate::WorkspaceState) file methods
    /// accept absolute or traversing-relative paths that resolve outside the
    /// workspace.  External files are handled with plain `std::fs` — no
    /// index updates.
    pub const fn allow_external_paths(mut self) -> Self {
        self.allow_external_paths = true;
        self
    }

    /// Speak sync under `prefix` rather than under the app name.
    ///
    /// The prefix namespaces the app's ALPNs (`<prefix>/pair/1`, `<prefix>/hello/1`,
    /// `<prefix>/ws/2`), so two apps on one network never reach each other. The sapphire
    /// apps keep the default, their names being distinctive; an app with a generic name
    /// (`photos`) sets one unlikely to collide, such as `example.org/photos`.
    ///
    /// It is the app's wire identity: changing it splits the app from every device still
    /// using the old one. It must be non-empty and at most [`MAX_PROTOCOL_PREFIX`] bytes,
    /// which a `static` context checks at compile time.
    pub const fn protocol_prefix_override(mut self, prefix: &'static str) -> Self {
        assert!(!prefix.is_empty(), "the protocol prefix is empty");
        assert!(
            prefix.len() <= MAX_PROTOCOL_PREFIX,
            "the protocol prefix is too long for an ALPN"
        );
        self.protocol_prefix = Some(prefix);
        self
    }

    /// The prefix of this app's sync ALPNs: the override, or the app name.
    pub fn protocol_prefix(&self) -> &'static str {
        self.protocol_prefix.unwrap_or(self.app_name)
    }

    /// Returns `true` if external (out-of-workspace) file access is permitted.
    pub fn allows_external_paths(&self) -> bool {
        self.allow_external_paths
    }

    /// Set the app cache directory directly.  Normally [`init`](Self::init)
    /// sets it; direct injection remains for hosts that resolve storage
    /// themselves.  Subsequent calls are silently ignored (first writer wins).
    pub fn set_cache_dir(&self, path: PathBuf) {
        let _ = self.cache_dir.set(path);
    }

    /// Return the app cache directory.
    ///
    /// # Panics
    /// Panics if neither [`init`](Self::init) nor [`set_cache_dir`](Self::set_cache_dir)
    /// has been called.
    pub fn cache_dir(&self) -> &Path {
        self.cache_dir
            .get()
            .map(|p| p.as_path())
            .expect("AppContext cache dir not initialised: init() failed for this category or was never called")
    }

    /// Compute the cache directory for a workspace rooted at `root`.
    ///
    /// Returns `{cache_dir}/{uuid}/` where `uuid` is the stable UUIDv8
    /// derived from the canonicalized `root` path.
    pub fn cache_dir_for(&self, root: &Path) -> PathBuf {
        self.cache_dir().join(path_uuid(root).to_string())
    }

    /// Return the directory where embedding models should be cached
    /// (`{cache_dir}/models`).
    pub fn model_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("models")
    }

    /// Set the app persistent-data directory directly (see
    /// [`set_cache_dir`](Self::set_cache_dir)).  Subsequent calls are
    /// silently ignored (first writer wins).
    pub fn set_data_dir(&self, path: PathBuf) {
        let _ = self.data_dir.set(path);
    }

    /// Return the app persistent-data directory.
    ///
    /// # Panics
    /// Panics if neither [`init`](Self::init) nor [`set_data_dir`](Self::set_data_dir)
    /// has been called.
    pub fn data_dir(&self) -> &Path {
        self.data_dir
            .get()
            .map(|p| p.as_path())
            .expect("AppContext data dir not initialised: init() failed for this category or was never called")
    }

    /// Return the directory that holds the app's workspaces on this host
    /// (`{data_dir}/workspaces`).
    ///
    /// # Panics
    /// Panics if neither [`init`](Self::init) nor [`set_data_dir`](Self::set_data_dir)
    /// has been called.
    pub fn workspaces_dir(&self) -> PathBuf {
        self.data_dir().join(WORKSPACES_DIR)
    }

    /// Return where the app's workspace goes when nobody names a place for it
    /// (`{data_dir}/workspaces/default`). See [`default_workspace_dir`] for a process
    /// without an initialised context.
    ///
    /// # Panics
    /// Panics if neither [`init`](Self::init) nor [`set_data_dir`](Self::set_data_dir)
    /// has been called.
    pub fn default_workspace_dir(&self) -> PathBuf {
        self.workspaces_dir().join(DEFAULT_WORKSPACE_NAME)
    }

    /// Return the directory the app's log file lives in (`{data_dir}/logs`).
    ///
    /// The same shape the bridge's own directory has: the log is part of the
    /// app's persistent state on this host, so it rides in the data tree.
    /// See [`crate::logging`].
    ///
    /// # Panics
    /// Panics if neither [`init`](Self::init) nor [`set_data_dir`](Self::set_data_dir)
    /// has been called.
    pub fn log_dir(&self) -> PathBuf {
        self.data_dir().join("logs")
    }

    /// Return the app's log directory if the data directory has been resolved,
    /// and `None` while it has not (see [`log_dir`](Self::log_dir)).
    ///
    /// This is what [`crate::logging::install`] asks: a context whose directories
    /// were never resolved has nowhere to put a log, and a server started that way
    /// serves with the console layer alone rather than failing over it.
    pub fn try_log_dir(&self) -> Option<PathBuf> {
        self.data_dir.get().map(|p| p.join("logs"))
    }

    /// Set the app config directory directly (see
    /// [`set_cache_dir`](Self::set_cache_dir)).  Subsequent calls are
    /// silently ignored (first writer wins).
    pub fn set_config_dir(&self, path: PathBuf) {
        let _ = self.config_dir.set(path);
    }

    /// Return the app config directory.
    ///
    /// # Panics
    /// Panics if neither [`init`](Self::init) nor [`set_config_dir`](Self::set_config_dir)
    /// has been called.
    pub fn config_dir(&self) -> &Path {
        self.config_dir
            .get()
            .map(|p| p.as_path())
            .expect("AppContext config dir not initialised: init() failed for this category or was never called")
    }

    /// Return the app config directory if it has been resolved, and `None`
    /// while it has not (see [`config_dir`](Self::config_dir)).
    pub fn try_config_dir(&self) -> Option<&Path> {
        self.config_dir.get().map(|p| p.as_path())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_protocol_prefix_is_the_app_name_unless_overridden() {
        static PLAIN: AppContext = AppContext::new("sapphire-journal");
        static OWN: AppContext =
            AppContext::new("photos").protocol_prefix_override("example.org/photos");
        assert_eq!(PLAIN.protocol_prefix(), "sapphire-journal");
        assert_eq!(OWN.protocol_prefix(), "example.org/photos");
        assert_eq!(OWN.app_name, "photos");
    }

    use super::*;
    use crate::app_dirs::AppKind;
    use crate::test_env::TestEnv;
    use tempfile::tempdir;

    /// Where the cache shares its root with the data, as on Windows (#365), it keeps to
    /// `<app>/cache`, apart from the data's workspace directories.
    #[test]
    fn a_cache_sharing_the_data_root_keeps_to_its_own_folder() {
        let _env = TestEnv::lock();
        let (shared, config) = (tempdir().unwrap(), tempdir().unwrap());
        TestEnv::set("SAPPHIRE_TESTJOURNAL5_CACHE_DIR", shared.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL5_DATA_DIR", shared.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL5_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal5")));
        ctx.try_init(AppKind::Server).unwrap();
        let app = shared
            .path()
            .canonicalize()
            .unwrap()
            .join("sapphire-testjournal5");
        assert_eq!(ctx.data_dir(), app);
        assert_eq!(ctx.cache_dir(), app.join("cache"));
    }

    /// A CLI that never initialises a context finds the same default workspace the server's
    /// initialised context does: `<data_dir>/workspaces/default`.
    #[test]
    fn the_default_workspace_is_under_the_data_dir_with_or_without_a_context() {
        let _env = TestEnv::lock();
        let (cache, data, config) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        TestEnv::set("SAPPHIRE_TESTJOURNAL6_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL6_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL6_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal6")));
        ctx.try_init(AppKind::Server).unwrap();
        let expected = data
            .path()
            .canonicalize()
            .unwrap()
            .join("sapphire-testjournal6")
            .join("workspaces")
            .join("default");
        assert_eq!(ctx.default_workspace_dir(), expected);
        assert_eq!(default_workspace_dir("sapphire-testjournal6"), expected);
        assert_eq!(
            ctx.workspaces_dir(),
            workspaces_dir("sapphire-testjournal6")
        );
        assert!(!expected.exists(), "resolving creates nothing");
    }

    #[test]
    fn init_sets_all_three_dirs_under_the_app_directory() {
        let _env = TestEnv::lock();
        let (cache, data, config) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        TestEnv::set("SAPPHIRE_TESTJOURNAL_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL_CONFIG_DIR", config.path());
        let ctx: &'static AppContext = Box::leak(Box::new(AppContext::new("sapphire-testjournal")));
        ctx.init(AppKind::Server);
        // `category_root` canonicalizes the env override (#162), so the expected side must
        // match — the same pattern `workspace.rs`'s own tests already use for a canonicalizing
        // code path.
        assert_eq!(
            ctx.cache_dir(),
            cache
                .path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal")
        );
        assert_eq!(
            ctx.data_dir(),
            data.path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal")
        );
        assert_eq!(
            ctx.config_dir(),
            config
                .path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal")
        );
    }

    #[test]
    fn init_is_idempotent_first_writer_wins() {
        let _env = TestEnv::lock();
        let (cache, data, config) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        TestEnv::set("SAPPHIRE_TESTJOURNAL2_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL2_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL2_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal2")));
        ctx.init(AppKind::Server);
        ctx.init(AppKind::Cli); // first writer wins — no change
        assert_eq!(
            ctx.cache_dir(),
            cache
                .path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal2")
        );
        assert_eq!(
            ctx.data_dir(),
            data.path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal2")
        );
        assert_eq!(
            ctx.config_dir(),
            config
                .path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal2")
        );
    }

    #[test]
    fn init_keeps_a_pre_split_flat_uuid_directory_in_place() {
        let _env = TestEnv::lock();
        let (cache, data, config) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        let uuid = "2f1c0000-0000-8000-8000-000000000000";
        std::fs::create_dir_all(cache.path().join("sapphire-testjournal4").join(uuid)).unwrap();
        TestEnv::set("SAPPHIRE_TESTJOURNAL4_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL4_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL4_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal4")));
        ctx.init(AppKind::Cli);
        let app_dir = cache
            .path()
            .canonicalize()
            .unwrap()
            .join("sapphire-testjournal4");
        assert_eq!(ctx.cache_dir(), app_dir);
        assert!(
            app_dir.join(uuid).is_dir(),
            "the flat pre-#129 layout is already the target shape"
        );
        assert!(!app_dir.join("cli").exists());
    }

    #[test]
    fn init_moves_keys_toml_from_the_cache_tree_into_the_data_tree() {
        let _env = TestEnv::lock();
        let (cache, data) = (tempdir().unwrap(), tempdir().unwrap());
        let config = tempdir().unwrap();
        let uuid = "2f1c0000-0000-8000-8000-000000000000";
        let cache_uuid = cache
            .path()
            .join("sapphire-testjournal5")
            .join("server")
            .join(uuid);
        std::fs::create_dir_all(&cache_uuid).unwrap();
        std::fs::write(cache_uuid.join("keys.toml"), "secret").unwrap();
        TestEnv::set("SAPPHIRE_TESTJOURNAL5_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL5_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL5_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal5")));
        ctx.init(AppKind::Server);
        let data_uuid = data.path().join("sapphire-testjournal5").join(uuid);
        assert_eq!(
            std::fs::read_to_string(data_uuid.join("keys.toml")).unwrap(),
            "secret"
        );
        assert!(!cache_uuid.join("keys.toml").exists());
    }

    #[test]
    fn cache_dir_for_appends_the_workspace_uuid() {
        let _env = TestEnv::lock();
        let (cache, data, config) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        TestEnv::set("SAPPHIRE_TESTJOURNAL3_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL3_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL3_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal3")));
        ctx.init(AppKind::Cli);
        let root = tempdir().unwrap();
        let uuid = crate::path_uuid(root.path()).to_string();
        assert_eq!(
            ctx.cache_dir_for(root.path()),
            cache
                .path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal3")
                .join(uuid)
        );
    }

    #[test]
    fn model_cache_dir_is_under_the_app_cache_directory() {
        let _env = TestEnv::lock();
        let (cache, data, config) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        TestEnv::set("SAPPHIRE_TESTJOURNAL6_CACHE_DIR", cache.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL6_DATA_DIR", data.path());
        TestEnv::set("SAPPHIRE_TESTJOURNAL6_CONFIG_DIR", config.path());
        let ctx: &'static AppContext =
            Box::leak(Box::new(AppContext::new("sapphire-testjournal6")));
        ctx.init(AppKind::Desktop);
        assert_eq!(
            ctx.model_cache_dir(),
            cache
                .path()
                .canonicalize()
                .unwrap()
                .join("sapphire-testjournal6")
                .join("models")
        );
    }
}
