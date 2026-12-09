//! What the client layer hands the views, and what they hand back.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use sapphire_backend::protocol::{
    CurrentWorkspace, DeviceInfo, EmbedInfoResult, PeersResult, StatusReport, UpdateStatus,
};
use sapphire_bridge_api::{
    ConfigEntry, ConfigFieldError, ConfigWriteResult, Entry, Scope, SettingDef, Value,
};
use sapphire_ipc::Endpoint;

/// Which application this GUI belongs to.
#[derive(Clone, Copy, Debug)]
pub struct AppIdentity {
    /// The app name, which names its server's endpoint and its marker (`.{app_name}`).
    pub app_name: &'static str,
    /// This GUI's version, for the handshake.
    pub version: &'static str,
}

/// Where the app server listens.
#[derive(Clone, Debug)]
pub struct Endpoints {
    /// The app server.
    pub app: Endpoint,
}

impl Endpoints {
    /// The built-in endpoint in this user's runtime directory.
    pub fn default_for(app_name: &str) -> sapphire_ipc::Result<Endpoints> {
        let dir = sapphire_ipc::runtime_dir()?;
        Ok(Endpoints {
            app: Endpoint::in_dir(app_name, dir),
        })
    }
}

/// The executable whose `service install` verb registers the app server.
#[derive(Clone, Debug)]
pub struct ServiceExes {
    /// The application's own CLI, or the desktop binary that carries it.
    pub app: PathBuf,
}

impl ServiceExes {
    /// The CLI next to the running executable — how the apps are shipped.
    pub fn siblings(app_name: &str) -> std::io::Result<ServiceExes> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().map(PathBuf::from).unwrap_or_default();
        let suffix = std::env::consts::EXE_SUFFIX;
        Ok(ServiceExes {
            app: dir.join(format!("{app_name}{suffix}")),
        })
    }

    /// For a desktop binary that carries the app server, the CLI and MCP as subcommands
    /// (#366): the app's server is this executable — the AppImage it runs from, inside one
    /// ([`service_exe`](corundum_framework_service::service_exe)).
    pub fn single_binary() -> std::io::Result<ServiceExes> {
        Ok(ServiceExes {
            app: service_exe()?,
        })
    }
}

/// Everything [`FrameworkClient::spawn`](super::FrameworkClient::spawn) needs.
#[derive(Clone, Debug)]
pub struct ClientConfig {
    /// Which application.
    pub app: AppIdentity,
    /// Where to connect.
    pub endpoints: Endpoints,
    /// What to run for "install & start".
    pub service_exes: ServiceExes,
    /// How often to refresh the snapshot.
    pub refresh: Duration,
    /// How long one process may take to answer a refresh (connect, handshake and calls)
    /// before it reads as not answering.
    pub fetch_timeout: Duration,
    /// How long a command may take; a join, which dials peers, gets three times this, and
    /// an install has [`install_timeout`](Self::install_timeout).
    pub command_timeout: Duration,
    /// How long `service install` may take. Long, because it may wait on an elevation
    /// (UAC) prompt a person has to answer.
    pub install_timeout: Duration,
}

impl ClientConfig {
    /// The defaults: built-in endpoints, sibling executables, a 2 s refresh, 30 s per
    /// command and 5 min for a service install. A desktop window started with `app::run`
    /// (the `eframe` feature) registers itself as the app server instead
    /// ([`ServiceExes::single_binary`]).
    pub fn new(app: AppIdentity) -> std::io::Result<ClientConfig> {
        Ok(ClientConfig {
            endpoints: Endpoints::default_for(app.app_name).map_err(std::io::Error::other)?,
            service_exes: ServiceExes::siblings(app.app_name)?,
            refresh: Duration::from_secs(2),
            fetch_timeout: Duration::from_secs(5),
            command_timeout: Duration::from_secs(30),
            install_timeout: Duration::from_secs(5 * 60),
            app,
        })
    }
}

/// One process, as last seen.
#[derive(Clone, Debug)]
pub enum Conn<T> {
    /// Nothing is listening.
    Absent,
    /// It answers, but speaks another API version. The message says which to update.
    Incompatible(String),
    /// It answered with an error, or the connection failed mid-call.
    Error(String),
    /// It answered.
    Up(T),
}

impl<T> Conn<T> {
    /// The state, when the process answered.
    pub fn up(&self) -> Option<&T> {
        match self {
            Conn::Up(t) => Some(t),
            _ => None,
        }
    }
}

/// The effective values of the window's settings, by key.
pub type GuiValues = BTreeMap<String, Value>;

/// What the app server said.
#[derive(Clone, Debug)]
pub struct ServerState {
    /// `server.info`.
    pub info: StatusReport,
    /// `workspace.current`: the one workspace the server serves, if it has one (#215).
    pub current: Option<CurrentWorkspace>,
    /// `server.update`; `None` from a server older than the method.
    pub update: Option<UpdateStatus>,
    /// `device.list`: the current workspace's ledger, retired devices included; `None`
    /// without a workspace, or when the server could not read it.
    pub devices: Option<Vec<DeviceInfo>>,
    /// `sync.peers`: who is connected and who was elected; `None` when the workspace does
    /// not sync.
    pub peers: Option<PeersResult>,
    /// `embed.info`: whether this server embeds, with what, and why not.
    pub embed: Option<EmbedInfoResult>,
    /// The window's settings (`gui.*`), effective values.
    pub gui: GuiValues,
}

#[cfg(test)]
impl ServerState {
    /// A running server serving `current`, with `update`, and nothing else to say.
    pub(crate) fn for_tests(
        current: Option<CurrentWorkspace>,
        update: Option<UpdateStatus>,
    ) -> ServerState {
        ServerState {
            info: StatusReport {
                running: true,
                version: Some("1".into()),
                pid: Some(1),
                managed_by: None,
                app: vec![],
            },
            current,
            update,
            devices: None,
            peers: None,
            embed: None,
            gui: GuiValues::new(),
        }
    }
}

/// The app server, as of the last refresh.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// The app server.
    pub server: Conn<ServerState>,
    /// `false` until the first refresh has finished.
    pub fetched: bool,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            server: Conn::Absent,
            fetched: false,
        }
    }
}

/// Something the user asked for.
#[derive(Clone, Debug)]
pub enum Command {
    /// Join the workspace a ticket names, placing it at `dir`, and switch the server to it.
    WorkspaceJoin {
        /// The invite ticket.
        ticket: String,
        /// Where the workspace goes on this host.
        dir: PathBuf,
        /// The name the invite was issued for; the host's name when absent.
        device_name: Option<String>,
        /// Take over the existing record of that name, keeping its device id.
        claim: bool,
    },
    /// Issue an invite ticket.
    DeviceInvite {
        /// The name the invited device will carry.
        name: String,
        /// How long the ticket stays valid, in seconds.
        ttl_secs: Option<u64>,
    },
    /// Retire a device.
    DeviceRetire {
        /// The device's name or id.
        selector: String,
    },
    /// Bring a retired device back.
    DeviceRestore {
        /// The device's name or id.
        selector: String,
    },
    /// Rename a device. The id never changes: content refers to it.
    DeviceRename {
        /// The device's name or id.
        selector: String,
        /// Its new name.
        name: String,
    },
    /// Set a device's election priority.
    DevicePrioritySet {
        /// The device's name or id.
        selector: String,
        /// `0..=255`; 0 opts the device out of the election.
        priority: u8,
    },
    /// Create (or adopt) a workspace in `dir` and switch the server to it, optionally
    /// syncing it.
    WorkspaceInit {
        /// The workspace directory.
        dir: PathBuf,
        /// Enable sync right after.
        sync: bool,
    },
    /// Switch the server to the existing workspace in `dir`.
    WorkspaceSelect {
        /// The workspace's root.
        dir: PathBuf,
    },
    /// Move the current workspace's folder to `dir`, which must not exist yet.
    WorkspaceMove {
        /// The new root.
        dir: PathBuf,
    },
    /// Stop serving the current workspace on this host; with `delete`, delete its folder.
    WorkspaceRemove {
        /// Also delete the folder and every file in it.
        delete: bool,
    },
    /// Start syncing the current workspace.
    SyncEnable,
    /// Stop syncing the current workspace.
    SyncDisable,
    /// Run the app's `service install`.
    ServiceInstall,
    /// Read the settings: the schema, the effective values and each scope's file.
    ConfigLoad,
    /// Write settings to one scope: `set` and `unset` are checked first, then written, in
    /// that order; the first failure stops it.
    ConfigWrite {
        /// The scope to write.
        scope: Scope,
        /// The keys to set, with their values.
        set: Vec<ConfigEntry>,
        /// The keys (or prefixes) to remove.
        unset: Vec<String>,
    },
    /// Restart the app server so its restart-only settings take effect, and wait until it
    /// is back.
    Restart,
}

/// The settings, as one [`Command::ConfigLoad`] read them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigState {
    /// Every setting the app server knows.
    pub schema: Vec<SettingDef>,
    /// Every setting's effective value.
    pub effective: Vec<Entry>,
    /// What each scope's file holds: `Device`, and `Workspace` only when a workspace is
    /// selected.
    pub by_scope: BTreeMap<Scope, Vec<Entry>>,
}

/// What a finished command produced.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandOutput {
    /// Nothing to show beyond success.
    Done,
    /// An invite ticket, to show once.
    Ticket(String),
    /// The settings [`Command::ConfigLoad`] read.
    Config(ConfigState),
    /// What a [`Command::ConfigWrite`] changed, and every key awaiting a restart.
    Written(ConfigWriteResult),
}

/// Why a command failed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandError {
    /// The message to show.
    pub message: String,
    /// The keys a rejected settings write names, each with what is wrong with it.
    pub fields: Vec<ConfigFieldError>,
}

impl From<String> for CommandError {
    fn from(message: String) -> CommandError {
        CommandError {
            message,
            fields: Vec::new(),
        }
    }
}

impl From<&str> for CommandError {
    fn from(message: &str) -> CommandError {
        message.to_owned().into()
    }
}

/// Names one sent command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommandId(pub u64);

/// How a sent command ended.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// Which command.
    pub id: CommandId,
    /// Its result; the error carries the message to show.
    pub result: Result<CommandOutput, CommandError>,
}

/// The executable a service runs: the running one, or the AppImage it runs from.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn service_exe() -> std::io::Result<PathBuf> {
    corundum_framework_service::service_exe()
}

/// A phone has no services: the running executable.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn service_exe() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}
