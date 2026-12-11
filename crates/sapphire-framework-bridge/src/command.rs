//! The `sapphire-bridge` command line.
//!
//! The same flat vocabulary every sapphire CLI speaks (2026-09-24 spec decisions 1/2), with
//! this bridge's own `log` beside it. Running it with no subcommand prints the help; `serve`
//! starts the bridge, and every other subcommand is a one-shot command against a running one. Two of them work directly on
//! the bridge directory instead — [`WorkgroupCommand::Create`], because there is nothing to
//! ask about a workgroup that does not exist yet, and [`DeviceCommand::Retire`], because the
//! control plane has no method for it. Both then see their effect immediately: the ledger is
//! re-read on every authorization.

// The transport is only assembled behind the `node` feature; the imports that build it are
// gated with it so a build without the feature stays warning-free.
#[cfg(feature = "node")]
use std::sync::Arc;

use std::io::Write as _;

use corundum_framework_service::{Environment, ServiceCommand, ServiceSpec, SystemManager};
use sapphire_bridge_api::{
    BRIDGE_NAME, ConfigCommand, EmbedInfoResult, EmbedRequest, EmbedSettingsResult,
    EmbeddingCommand, InviteParams, JoinParams, PeerInfo, StatusResult,
};
use sapphire_bridge_client::BridgeClient;
use sapphire_ipc::Endpoint;

use crate::embed_settings;
use crate::error::{Error, Result};
use crate::status::StatusFile;
use crate::workgroup::Workgroup;
use crate::{Bridge, BridgeDir, InstanceLock};

/// The bridge daemon's commands.
///
/// The same flat vocabulary every sapphire CLI speaks (2026-09-24 spec decisions
/// 1/2), with this bridge's own `log` beside it. The bridge keeps its own enum
/// rather than reusing the app side's `FrameworkCommand`: that dispatcher takes an
/// `AppServer`, and this crate is the switchboard *above* app servers — it must not
/// depend on the `-server` crate. Two verbs work directly on the bridge directory
/// instead of over IPC: `workgroup create`, because there is nothing to ask about a
/// workgroup that does not exist yet, and `device retire`, because the control
/// plane has no method for it. Both see their effect at once: the ledger is
/// re-read on every authorization.
#[derive(Debug, clap::Subcommand)]
pub enum BridgeCommand {
    /// Run the bridge in this process.
    Serve,
    /// Report what the bridge knows — live, or from the last snapshot it wrote.
    Status,
    /// Restart the running bridge in place, so restart-only settings take effect.
    Restart,
    /// Show the bridge's log. Bridge-specific: only this process writes one.
    Log {
        /// Keep printing as the log grows, as `tail -f` does.
        #[arg(long)]
        follow: bool,
        /// How many lines of the log's end to show.
        #[arg(long, default_value = "20")]
        lines: usize,
    },
    /// Install, remove or report this host's bridge service.
    #[command(subcommand)]
    Service(ServiceCommand),
    /// Replace this executable with the newest release.
    /// Restart the service afterwards to run it.
    Update(sapphire_framework_update::UpdateArgs),
    /// What the workgroup contains — read-only.
    #[command(subcommand)]
    Workspace(WorkspaceCommand),
    /// This host's workgroup.
    #[command(subcommand)]
    Workgroup(WorkgroupCommand),
    /// The workgroup's devices.
    #[command(subcommand)]
    Device(DeviceCommand),
    /// The embedding models: the workgroup's local and remote one, and this device's
    /// switches and API key.
    #[command(subcommand)]
    Embedding(EmbeddingCommand),
    /// The settings, by key: list, get, set and unset.
    #[command(subcommand)]
    Config(ConfigCommand),
}

/// The service this binary installs.
///
/// The unit runs the bare binary with `serve`, so a service manager starts a bridge and
/// nothing else. The description names `version`, so whoever reads the installed unit can
/// tell which build it starts without inspecting the binary; the frame is what an app's own
/// spec says too.
pub fn bridge_service_spec(version: &str) -> ServiceSpec {
    ServiceSpec {
        app_name: "sapphire-bridge",
        description: format!("Sapphire bridge daemon {version}"),
        args: vec!["serve".to_owned()],
        // The first label sapphire registered on macOS; corundum retires its own earlier
        // one (net.sapphire-turtle.sapphire-bridge) by itself (#385).
        legacy_labels: vec!["net.fireturtle.sapphire.sapphire-bridge".to_owned()],
        post_install: None,
    }
}

/// Where `sapphire-bridge` is released: this repository's `v<version>` releases, as
/// `sapphire-bridge-headless-<os>-<arch>`, signed with sapphire-turtle's key (#402).
pub fn bridge_release_source() -> sapphire_framework_update::ReleaseSource {
    sapphire_framework_update::ReleaseSource::github("sapphire-turtle", "sapphire-framework")
        .asset("sapphire-bridge-headless")
        .cargo_crate("sapphire-bridge-headless")
        .pubkey(sapphire_framework_update::UPDATE_PUBKEY)
}

/// `device` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum DeviceCommand {
    /// List the workgroup's devices, and which are reachable.
    List,
    /// Create an invite ticket for a device that is about to join.
    Invite {
        /// What the joining device will be called.
        #[arg(long)]
        name: String,
        /// How long the invite stays good, in seconds.
        #[arg(long)]
        ttl: Option<u64>,
        /// The workgroup to invite into, by name or id.
        #[arg(long)]
        workgroup: Option<String>,
    },
    /// Retire a device, so it may no longer connect.
    ///
    /// The record stays as a tombstone: a device id is written into synced content and must
    /// keep resolving.
    Retire {
        /// The device's name or id.
        selector: String,
    },
    /// Rename a device. The id never changes: content refers to it.
    Rename {
        /// The device's name or id.
        selector: String,
        /// Its new name.
        name: String,
    },
    /// Show or set a device's election priority (0-255; 0 = never primary or secondary).
    /// A device of strictly higher priority takes the primary role over from its holder;
    /// equal priorities never move a role already held.
    Priority {
        /// The device's name or id.
        selector: String,
        /// The new priority. Omit to show the current one.
        priority: Option<u8>,
    },
}

/// `workgroup` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum WorkgroupCommand {
    /// Found a workgroup on this host.
    Create {
        /// The workgroup's name.
        name: String,
        /// This host's device name inside it.
        #[arg(long)]
        device_name: String,
    },
    /// Show the workgroup this host belongs to.
    List,
    /// Join the workgroup a ticket names.
    Join {
        /// The ticket the inviting device printed.
        ticket: String,
        /// The name this device will carry. Defaults to this host's name.
        #[arg(long)]
        device_name: Option<String>,
    },
}

/// `workspace` subcommands.
#[derive(Debug, clap::Subcommand)]
pub enum WorkspaceCommand {
    /// List the workspaces this host serves.
    List,
}

impl BridgeCommand {
    /// Carry out the command, returning the process exit code.
    pub async fn dispatch(self, version: &'static str) -> Result<i32> {
        self.dispatch_with(version, None).await
    }

    /// As [`BridgeCommand::dispatch`], with the factory `serve` builds embedding providers
    /// with, from the settings, for as long as it runs.
    pub async fn dispatch_with(
        self,
        version: &'static str,
        embed: Option<crate::EmbedFactory>,
    ) -> Result<i32> {
        match self {
            BridgeCommand::Serve => run(version, embed).await,
            BridgeCommand::Status => status(version).await,
            BridgeCommand::Restart => restart(version).await,
            BridgeCommand::Log { follow, lines } => log_command(follow, lines),
            // The service manager's own words, not the bridge's: `Environment::detect` reads
            // this machine once, so the deciding is a function of a value the test can build.
            BridgeCommand::Service(command) => {
                let spec = bridge_service_spec(version);
                command
                    .run(&spec, &Environment::detect(), &SystemManager)
                    .map_err(Error::from)
            }
            BridgeCommand::Update(args) => sapphire_framework_update::run(
                &args,
                &bridge_release_source(),
                BRIDGE_NAME,
                version,
            )
            .await
            .map_err(Error::from),
            BridgeCommand::Workspace(command) => match command {
                WorkspaceCommand::List => workspace_list(version).await,
            },
            BridgeCommand::Workgroup(command) => match command {
                WorkgroupCommand::Create { name, device_name } => {
                    workgroup_create(version, &name, &device_name).await
                }
                WorkgroupCommand::List => workgroup_list(),
                WorkgroupCommand::Join {
                    ticket,
                    device_name,
                } => workgroup_join(version, ticket, device_name).await,
            },
            BridgeCommand::Device(command) => match command {
                DeviceCommand::List => device_list(version).await,
                DeviceCommand::Invite {
                    name,
                    ttl,
                    workgroup,
                } => device_invite(version, name, ttl, workgroup).await,
                DeviceCommand::Retire { selector } => device_retire(version, &selector).await,
                DeviceCommand::Rename { selector, name } => {
                    device_rename(version, &selector, &name).await
                }
                DeviceCommand::Priority { selector, priority } => {
                    device_priority(version, &selector, priority).await
                }
            },
            BridgeCommand::Embedding(command) => embedding(version, command).await,
            BridgeCommand::Config(command) => config(version, command).await,
        }
    }
}

// ── embedding ───────────────────────────────────────────────────────────────

/// `embedding …`: through the running bridge, or — when none runs — on the files, so a
/// device can be set up before its bridge starts.
async fn embedding(version: &str, command: EmbeddingCommand) -> Result<i32> {
    let request = command.request()?;
    let (report, offline) = match connect(version).await? {
        Some(client) => (client.embed_request(request).await?, false),
        None => (embedding_offline(&BridgeDir::open()?, request)?, true),
    };
    for line in sapphire_bridge_api::describe(&report) {
        println!("{line}");
    }
    if offline {
        println!("(the bridge is not running; it applies these settings when it starts)");
    }
    Ok(0)
}

/// Carry out `request` on the files of `dir`, and report what they resolve to. Nothing is
/// loaded, so the report says only whether the bridge would embed.
fn embedding_offline(dir: &BridgeDir, request: EmbedRequest) -> Result<EmbedSettingsResult> {
    embed_settings::apply(dir, request)?;
    let (resolved, _) = embed_settings::load(dir, embed_settings::avx2())?;
    let info = EmbedInfoResult {
        enabled: resolved.active.is_some(),
        note: resolved.note.clone(),
        ..EmbedInfoResult::default()
    };
    Ok(resolved.report(info))
}

// ── config ──────────────────────────────────────────────────────────────────

/// What `config set` and `config unset` print when the batch only reached the files.
const OFFLINE_NOTE: &str = "the bridge is not running; it applies these settings when it starts";

/// What `config set --restart` and `config unset --restart` say when no bridge runs.
const NOTHING_TO_RESTART: &str = "the bridge is not running; nothing to restart";

/// A write's result, or — when the bridge rejected the batch and named its keys — `None`
/// after printing the error and one `{key}: {message}` line per key.
fn rejected_batch<T>(result: sapphire_ipc::Result<T>) -> Option<sapphire_ipc::Result<T>> {
    use sapphire_bridge_client::ConfigFieldErrorsExt;
    if let Err(err @ sapphire_ipc::Error::Rpc(rpc)) = &result
        && let Some(fields) = sapphire_bridge_api::ConfigFieldErrors::from_rpc(rpc)
    {
        eprintln!("sapphire-bridge: {err}");
        for line in fields.lines() {
            eprintln!("{line}");
        }
        return None;
    }
    Some(result)
}

/// `config …`: through the running bridge, or — when none runs — on the files, so a
/// device can be set up before its bridge starts.
async fn config(version: &str, command: ConfigCommand) -> Result<i32> {
    let Some(client) = connect(version).await? else {
        let printed = config_offline(&BridgeDir::open()?, command)?;
        for line in printed.out {
            println!("{line}");
        }
        for line in printed.err {
            eprintln!("{line}");
        }
        return Ok(printed.code);
    };
    // With `--restart`, the bridge restarts once the batch is written, so there is no
    // restart left to ask for.
    let write = |result: sapphire_bridge_api::ConfigWriteResult, restart: bool| {
        if !restart && !result.pending_restart.is_empty() {
            println!("restart required: run `sapphire-bridge restart`");
        }
    };
    match command {
        ConfigCommand::List { scope, show_origin } => {
            let entries = client.config_list(scope.scope()).await?.entries;
            for line in sapphire_bridge_api::describe_entries(&entries, show_origin) {
                println!("{line}");
            }
        }
        ConfigCommand::Get { key } => match client.config_get(&key).await {
            Ok(entry) => {
                for line in sapphire_bridge_api::describe_entries(&[entry], false) {
                    println!("{line}");
                }
            }
            // On stderr: `$(sapphire-bridge config get k)` must not take it for the value.
            Err(err) => {
                eprintln!("{err}");
                return Ok(1);
            }
        },
        ConfigCommand::Set {
            entries,
            scope,
            stdin,
            restart,
        } => {
            let schema = client.config_schema().await?.settings;
            let entries = sapphire_bridge_api::parse_entries(&schema, &entries, stdin)
                .map_err(Error::Config)?;
            let result = client.config_set(scope.scope(), entries).await;
            let Some(result) = rejected_batch(result) else {
                return Ok(1);
            };
            write(result?, restart);
            if restart {
                return restart_and_wait(&client).await;
            }
        }
        ConfigCommand::Unset {
            keys,
            scope,
            restart,
        } => {
            let result = client.config_unset(scope.scope(), keys).await;
            let Some(result) = rejected_batch(result) else {
                return Ok(1);
            };
            write(result?, restart);
            if restart {
                return restart_and_wait(&client).await;
            }
        }
    }
    Ok(0)
}

/// What an offline `config` command prints, and its exit code.
#[derive(Debug)]
struct Printed {
    /// The exit code.
    code: i32,
    /// Lines for stdout: the answer.
    out: Vec<String>,
    /// Lines for stderr: why there is no answer.
    err: Vec<String>,
}

impl Printed {
    fn ok(out: Vec<String>) -> Printed {
        Printed {
            code: 0,
            out,
            err: Vec::new(),
        }
    }

    fn failed(err: String) -> Printed {
        Printed {
            code: 1,
            out: Vec::new(),
            err: vec![err],
        }
    }
}

/// Carry out `command` on the files of `dir`: what to print, and the exit code.
fn config_offline(dir: &BridgeDir, command: ConfigCommand) -> Result<Printed> {
    use sapphire_framework_settings::{Op, apply, get, list};

    // Checked before anything is written: the user asked for a restart, and a write that
    // took effect with none would be a surprise.
    if let ConfigCommand::Set { restart: true, .. } | ConfigCommand::Unset { restart: true, .. } =
        command
    {
        return Ok(Printed::failed(NOTHING_TO_RESTART.to_owned()));
    }
    let reg = crate::settings::registry(dir)?;
    let done = || Ok(Printed::ok(vec![OFFLINE_NOTE.to_owned()]));
    match command {
        ConfigCommand::List { scope, show_origin } => {
            let entries = list(&reg, scope.scope(), None)?;
            Ok(Printed::ok(sapphire_bridge_api::describe_entries(
                &entries,
                show_origin,
            )))
        }
        ConfigCommand::Get { key } => match get(&reg, &key) {
            Ok(entry) => Ok(Printed::ok(sapphire_bridge_api::describe_entries(
                &[entry],
                false,
            ))),
            Err(err) => Ok(Printed::failed(err.to_string())),
        },
        ConfigCommand::Set {
            entries,
            scope,
            stdin,
            restart: _,
        } => {
            let entries = sapphire_bridge_api::parse_entries(&reg.schema(), &entries, stdin)
                .map_err(Error::Config)?;
            let ops = entries
                .into_iter()
                .map(|e| Op::Set {
                    key: e.key,
                    value: e.value,
                })
                .collect();
            apply(&reg, scope.scope(), ops)?;
            done()
        }
        ConfigCommand::Unset { keys, scope, .. } => {
            let ops = keys.into_iter().map(|key| Op::Unset { key }).collect();
            apply(&reg, scope.scope(), ops)?;
            done()
        }
    }
}

// ── run ─────────────────────────────────────────────────────────────────────

/// Run the bridge in this process — what `serve` means.
///
/// A second start is a normal thing to do by accident, so "already running" is a reported
/// outcome, not an error.
async fn run(version: &'static str, embed: Option<crate::EmbedFactory>) -> Result<i32> {
    let dir = BridgeDir::open()?;
    // Held for as long as the bridge runs; dropping it frees the next start. The lock is
    // taken before anything reads `config.toml` or `node.key`, so a directory of a newer format
    // stops us here rather than after a new identity has been minted (see `BridgeDir::at`).
    let _lock = match InstanceLock::acquire(&dir) {
        Ok(lock) => lock,
        // Not an error: starting the bridge twice is a normal thing to do by accident, and
        // the answer is the pid of the one that is already there.
        Err(Error::AlreadyRunning(pid)) => {
            println!("the bridge is already running (pid {pid})");
            return Ok(1);
        }
        Err(err) => return Err(err),
    };

    // One writer, guaranteed by the lock above: the log file is this bridge's alone for
    // as long as it runs, and the guard keeps the writer thread alive until the run ends.
    let _log = crate::logging::install(&dir)?;
    // The record's first line names the run, so a log read across restarts shows where one
    // bridge's story ended and the next began.
    tracing::info!(
        target: crate::logging::BRIDGE_TARGET,
        "sapphire-bridge {version} starting (pid {})",
        std::process::id()
    );
    raise_open_file_limit();
    // The lock and the log stay across restarts: the pid, the lock file and the log file
    // are the same before and after one. Each build reads the settings again.
    crate::serve_restarting(|| {
        let dir = dir.clone();
        let embed = embed.clone();
        async move {
            let mut bridge = build_bridge(dir, version).await?;
            if let Some(factory) = embed {
                bridge = bridge.embed_factory(factory);
            }
            Ok(bridge)
        }
    })
    .await?;
    Ok(0)
}

/// Start this host's bridge inside the calling process, on the current tokio runtime: what
/// `serve` does, for a host with no separate daemon (a phone app, which runs the bridge
/// beside its own server and GUI).
///
/// The directory and the endpoints are the standard ones, so the caller points them where
/// it wants with `SAPPHIRE_BRIDGE_DIR` and `SAPPHIRE_RUNTIME_DIR` (and chooses the IPC
/// carrier) first. The single-instance lock is held by the returned task for as long as the
/// bridge runs. The bridge's own log file is not installed: the host's subscriber is the
/// process's. No embedding provider is offered.
pub async fn serve_in_process(
    version: &'static str,
) -> Result<tokio::task::JoinHandle<Result<()>>> {
    let dir = BridgeDir::open()?;
    let lock = InstanceLock::acquire(&dir)?;
    tracing::info!(
        target: crate::logging::BRIDGE_TARGET,
        "sapphire-bridge {version} starting in-process"
    );
    raise_open_file_limit();
    // The first bridge is built here, so a configuration that cannot start is the caller's
    // error now rather than the task's later; a restart builds the next ones in the task.
    let mut first = Some(build_bridge(dir.clone(), version).await?);
    Ok(tokio::spawn(async move {
        let _lock = lock;
        crate::serve_restarting(move || {
            let first = first.take();
            let dir = dir.clone();
            async move {
                match first {
                    Some(bridge) => Ok(bridge),
                    None => build_bridge(dir, version).await,
                }
            }
        })
        .await
    }))
}

/// Raise the soft limit on open files to the hard one (capped at `kern.maxfilesperproc` on
/// macOS), and record it. macOS starts the bridge from launchd with 256 descriptors; a
/// network change spends many at once, and with none left iroh's interface watcher
/// (`netdev`) falls back to a system call that crashes the process (#419).
fn raise_open_file_limit() {
    match corundum_framework_platform::limits::raise_open_files() {
        Ok(Some(limit)) => tracing::debug!(
            target: crate::logging::BRIDGE_TARGET,
            "open files are limited to {} (from {})",
            limit.now,
            limit.before
        ),
        // No such limit on this OS.
        Ok(None) => {}
        Err(e) => tracing::warn!(
            target: crate::logging::BRIDGE_TARGET,
            "could not raise the open-file limit: {e}"
        ),
    }
}

/// The bridge this host should run: the iroh transport, over the directory's configuration.
#[cfg(feature = "node")]
async fn build_bridge(dir: BridgeDir, version: &'static str) -> Result<Bridge> {
    // Read once, and hand the same configuration to the bridge: it would otherwise read
    // `[net]` again when it starts its loops, and the two reads could disagree.
    let net = crate::net::load(&dir.config_toml())?;
    // The workgroup's published `[net]` is read inside `bind_for_workgroup`, so a
    // publish that landed between the two reads is not split across them either.
    let transport = Arc::new(
        crate::iroh::bind_for_workgroup(
            &dir.node_key(),
            &net,
            crate::workgroup::Workgroup::open(&dir)?.as_ref(),
        )
        .await?,
    );
    Ok(Bridge::new(dir, transport, version)?.net(net))
}

/// Without the `node` feature there is no transport to reach other devices with.
#[cfg(not(feature = "node"))]
async fn build_bridge(_dir: BridgeDir, _version: &'static str) -> Result<Bridge> {
    Err(Error::Config(
        "this build has no peer transport; rebuild sapphire-bridge with the `node` feature"
            .to_owned(),
    ))
}

// ── one-shot commands ───────────────────────────────────────────────────────

/// Connect to the running bridge, or `None` when no sapphire-bridge is running.
///
/// Never starts one: asking a question about the bridge must not bring a daemon up.
async fn connect(version: &str) -> Result<Option<BridgeClient>> {
    let endpoint = Endpoint::in_dir(BRIDGE_NAME, sapphire_ipc::runtime_dir()?);
    if !sapphire_ipc::probe(&endpoint).await? {
        return Ok(None);
    }
    Ok(Some(BridgeClient::connect("cli", version).await?))
}

/// How long `restart` and `--restart` wait for the bridge to come back.
const RESTART_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// How often they look.
const RESTART_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// `restart`: restart the running bridge in place, and wait until it answers again.
async fn restart(version: &str) -> Result<i32> {
    let Some(client) = connect(version).await? else {
        println!("no sapphire-bridge is running");
        return Ok(1);
    };
    restart_and_wait(&client).await
}

/// Ask the bridge `client` is connected to to restart, and wait until it is back.
///
/// "Back" is two facts in order: the connection that asked has closed — the old bridge
/// stopped serving, and its listener with it — and the control endpoint answers again. The
/// first is watched on the connection itself rather than by probing, so a restart quicker
/// than one poll is still seen.
async fn restart_and_wait(client: &BridgeClient) -> Result<i32> {
    client.restart().await?;
    let endpoint = Endpoint::in_dir(BRIDGE_NAME, sapphire_ipc::runtime_dir()?);
    let deadline = tokio::time::Instant::now() + RESTART_TIMEOUT;
    let came_back = async {
        client.closed().await;
        while !sapphire_ipc::probe(&endpoint).await.unwrap_or(false) {
            tokio::time::sleep(RESTART_POLL).await;
        }
    };
    if tokio::time::timeout_at(deadline, came_back).await.is_err() {
        return Err(Error::Peer(format!(
            "the bridge did not come back within {} s",
            RESTART_TIMEOUT.as_secs()
        )));
    }
    println!("the bridge restarted");
    Ok(0)
}

/// Report what the running bridge knows about itself.
///
/// A live bridge answers on the control plane, where every fact is current. A bridge that
/// has stopped still has a story worth telling — which app servers were connected, what the
/// workgroup looked like — so when nothing answers, the last snapshot of `status.json` is
/// reported instead, printed the same way so nobody has to learn two formats.
async fn status(version: &str) -> Result<i32> {
    let report = match connect(version).await? {
        Some(client) => Some(StatusReport::live(
            client.status().await?,
            client.peers().await?.peers,
        )?),
        None => read_status_report()?,
    };
    let Some(report) = report else {
        println!("no sapphire-bridge is running");
        return Ok(1);
    };

    println!(
        "sapphire-bridge {} (node {}, {} workspace(s)){}",
        report.status.version,
        report.status.node_id,
        report.status.routes.len(),
        if report.stale {
            " — last seen before the bridge stopped"
        } else {
            ""
        }
    );
    match report.status.workgroup {
        Some(workgroup) => println!(
            "workgroup {} ({}), {} device(s)",
            workgroup.name, workgroup.workgroup_id, workgroup.devices
        ),
        None => println!("no workgroup"),
    }
    // One embedding line, whatever the source: disabled, or the model and dimension and
    // whether it is in memory. A snapshot from before the line existed has nothing to say,
    // and prints nothing rather than claiming the host does not embed.
    if let Some(embedding) = &report.status.embedding {
        println!("{}", embedding_line(embedding));
    }
    for peer in report.peers {
        println!(
            "  {} {} {}{}",
            peer.name,
            peer.device_id,
            if peer.node_id.is_empty() {
                "-".to_owned()
            } else {
                peer.node_id
            },
            if peer.connected { " (online)" } else { "" }
        );
    }
    for route in report.status.routes {
        println!(
            "  {} {} {}{}",
            route.workspace_id,
            route.app_name,
            route.root.display(),
            if route.owner_online { " (online)" } else { "" }
        );
    }
    Ok(0)
}

/// The one `bridge status` embedding line: disabled, or the model, its dimension and
/// whether it is loaded.
fn embedding_line(embedding: &EmbedInfoResult) -> String {
    if !embedding.enabled {
        return "embedding disabled".to_owned();
    }
    match &embedding.model {
        Some(model) => format!(
            "embedding {} ({} dimension(s)), {}",
            model.model,
            model.dimension,
            if embedding.loaded {
                "loaded"
            } else {
                "not loaded"
            }
        ),
        // An enabled embedding with no model is a provider that is up but has nothing to
        // say; report it as such rather than inventing a model.
        None => format!(
            "embedding enabled, {}",
            if embedding.loaded {
                "loaded"
            } else {
                "not loaded"
            }
        ),
    }
}

/// What `bridge status` prints: the control plane's answer, or the last snapshot.
struct StatusReport {
    status: StatusResult,
    peers: Vec<PeerInfo>,
    /// Whether this came from the file a stopped bridge left behind.
    stale: bool,
}

impl StatusReport {
    /// A live answer: the control plane's own status and device list.
    fn live(status: StatusResult, peers: Vec<PeerInfo>) -> Result<StatusReport> {
        Ok(StatusReport {
            status,
            peers,
            stale: false,
        })
    }
}

/// The last snapshot `status.json` holds, as a report.
///
/// `None` when the bridge has never run here; an unreadable snapshot is an error rather
/// than something to guess at.
fn read_status_report() -> Result<Option<StatusReport>> {
    let dir = BridgeDir::open()?;
    match StatusFile::load(&dir.status_json())? {
        None => Ok(None),
        Some(snapshot) => Ok(Some(StatusReport {
            peers: snapshot
                .peers
                .iter()
                .map(|p| PeerInfo {
                    device_id: p.device_id,
                    name: p.name.clone(),
                    node_id: p.node_id.clone(),
                    connected: p.connected,
                    priority: sapphire_bridge_api::DEFAULT_PRIORITY,
                    availability: None,
                })
                .collect(),
            status: StatusResult {
                version: snapshot.version,
                node_id: snapshot.node_id,
                workgroup: snapshot.workgroup,
                routes: snapshot.routes,
                // The last snapshot recorded what the bridge was embedding; a snapshot
                // written before the line existed simply has none.
                embedding: snapshot.embedding,
            },
            stale: true,
        })),
    }
}

/// Show the end of the bridge's log, and with `--follow` keep showing it.
///
/// Works directly on the bridge directory: the log is a file this user already owns, and
/// asking to read it must not bring a daemon up. A bridge that has never run here has no
/// log, which is reported rather than failed.
fn log_command(follow: bool, lines: usize) -> Result<i32> {
    let dir = BridgeDir::open()?;
    if !follow {
        let lines = crate::logging::tail(&dir, lines)?;
        if lines.is_empty() {
            println!("the bridge has not written a log yet");
            return Ok(1);
        }
        let mut out = std::io::stdout().lock();
        for line in &lines {
            writeln!(out, "{line}").map_err(Error::Io)?;
        }
        return Ok(0);
    }
    // Following never returns on its own; the process is interrupted instead, exactly as
    // `tail -f` ends.
    let mut out = std::io::stdout().lock();
    crate::logging::follow(&dir, lines, &mut out, || false)?;
    Ok(0)
}

/// List the workgroup's devices, as the running bridge sees them.
async fn device_list(version: &str) -> Result<i32> {
    let Some(client) = connect(version).await? else {
        println!("no sapphire-bridge is running");
        return Ok(1);
    };
    let peers = client.peers().await?;
    if peers.peers.is_empty() {
        println!("no devices");
        return Ok(0);
    }
    let roles = peers.roles.clone();
    for peer in peers.peers {
        let held: Vec<String> = roles
            .iter()
            .filter_map(|r| {
                if r.primary == Some(peer.device_id) {
                    Some(format!("primary:{}", r.workspace_id))
                } else if r.secondary == Some(peer.device_id) {
                    Some(format!("secondary:{}", r.workspace_id))
                } else {
                    None
                }
            })
            .collect();
        println!(
            "{} {} {} p{}{}{}{}",
            peer.name,
            peer.device_id,
            if peer.node_id.is_empty() {
                "-".to_owned()
            } else {
                peer.node_id
            },
            peer.priority,
            peer.availability
                .map(|a| format!(" a{a}"))
                .unwrap_or_default(),
            if peer.connected { " (online)" } else { "" },
            if held.is_empty() {
                String::new()
            } else {
                format!(" [{}]", held.join(" "))
            },
        );
    }
    Ok(0)
}

/// Show or set a device's priority. Through the running bridge when there is one, else
/// straight into the ledger, like `device retire`.
async fn device_priority(version: &str, selector: &str, priority: Option<u8>) -> Result<i32> {
    match priority {
        Some(priority) => {
            if let Some(client) = connect(version).await? {
                let set = client
                    .device_priority_set(sapphire_bridge_api::DevicePrioritySetParams {
                        selector: selector.to_owned(),
                        priority,
                    })
                    .await?;
                println!("{} ({}) priority {}", set.name, set.device_id, set.priority);
                return Ok(0);
            }
            let dir = BridgeDir::open()?;
            let Some(workgroup) = Workgroup::open(&dir)? else {
                println!("this host has not joined a workgroup");
                return Ok(1);
            };
            let device = workgroup.set_priority(selector, priority)?;
            println!(
                "{} ({}) priority {}",
                device.name, device.id, device.priority
            );
            Ok(0)
        }
        None => {
            let dir = BridgeDir::open()?;
            let Some(workgroup) = Workgroup::open(&dir)? else {
                println!("this host has not joined a workgroup");
                return Ok(1);
            };
            let devices = workgroup.devices()?;
            let device = devices.resolve(selector)?;
            println!(
                "{} ({}) priority {}",
                device.name, device.id, device.priority
            );
            Ok(0)
        }
    }
}

/// Create an invite ticket, printed alone on its line so it can be piped.
///
/// The running bridge composes it: the ticket names the address a joiner must dial, and only
/// the bridge holds the bound endpoint. Asking must not start a bridge, so a host with none
/// running is reported, not started.
async fn device_invite(
    version: &str,
    name: String,
    ttl: Option<u64>,
    workgroup: Option<String>,
) -> Result<i32> {
    let Some(client) = connect(version).await? else {
        println!("no sapphire-bridge is running");
        return Ok(1);
    };
    let invite = client
        .invite(InviteParams {
            name,
            ttl,
            workgroup,
        })
        .await
        .map_err(Error::Ipc)?;
    // The ticket on its own line, and nothing else on that line: this is the one output a
    // user is meant to pipe into the joining device.
    println!("{}", invite.ticket);
    Ok(0)
}

/// Join the workgroup a ticket names.
///
/// The running bridge does the pairing: it holds the endpoint the exchange runs over, and it
/// is the process that must go on to serve the workgroup this host is joining. Asking must
/// not start a bridge, so a host with none running is reported, not started.
async fn workgroup_join(version: &str, ticket: String, device_name: Option<String>) -> Result<i32> {
    let Some(client) = connect(version).await? else {
        println!("no sapphire-bridge is running");
        return Ok(1);
    };
    let joined = client
        .join(JoinParams {
            ticket,
            device_name,
        })
        .await
        .map_err(Error::Ipc)?;
    println!(
        "joined workgroup {} ({}); this device is {}",
        joined.workgroup_name, joined.workgroup_id, joined.device_id
    );
    Ok(0)
}

/// Retire a device in the ledger.
///
/// A running bridge does it over the control plane, so one process writes the ledger; a
/// stopped one is edited directly, as before. Either way this host's own device is refused.
async fn device_retire(version: &str, selector: &str) -> Result<i32> {
    if let Some(client) = connect(version).await? {
        let retired = client
            .device_retire(sapphire_bridge_api::DeviceRetireParams {
                selector: selector.to_owned(),
                name: None,
                priority: None,
            })
            .await?;
        println!("retired device {} ({})", retired.name, retired.device_id);
        return Ok(0);
    }
    let dir = BridgeDir::open()?;
    let Some(workgroup) = Workgroup::open(&dir)? else {
        println!("this host has not joined a workgroup");
        return Ok(1);
    };
    let device = workgroup.retire_device(selector, &this_node_id(&dir)?)?;
    println!("retired device {} ({})", device.name, device.id);
    Ok(0)
}

/// Rename a device in the ledger, through the running bridge when there is one, else
/// straight into the ledger, like `device retire`.
async fn device_rename(version: &str, selector: &str, name: &str) -> Result<i32> {
    if let Some(client) = connect(version).await? {
        let renamed = client
            .device_rename(sapphire_bridge_api::DeviceRenameParams {
                selector: selector.to_owned(),
                name: name.to_owned(),
            })
            .await?;
        println!("renamed device {} ({})", renamed.name, renamed.device_id);
        return Ok(0);
    }
    let dir = BridgeDir::open()?;
    let Some(workgroup) = Workgroup::open(&dir)? else {
        println!("this host has not joined a workgroup");
        return Ok(1);
    };
    let device = workgroup.rename_device(selector, name)?;
    println!("renamed device {} ({})", device.name, device.id);
    Ok(0)
}

/// Found a workgroup, recording this host as its first device.
///
/// A running bridge does it over the control plane and serves the workgroup at once; a
/// stopped one is written directly, as before.
async fn workgroup_create(version: &str, name: &str, device_name: &str) -> Result<i32> {
    if let Some(client) = connect(version).await? {
        let created = client
            .workgroup_create(sapphire_bridge_api::WorkgroupCreateParams {
                name: name.to_owned(),
                device_name: device_name.to_owned(),
            })
            .await?;
        println!(
            "created workgroup {} ({}); this device is {} ({})",
            created.name, created.workgroup_id, device_name, created.device_id
        );
        return Ok(0);
    }
    let dir = BridgeDir::open()?;
    // The directory is opened first, so a format we do not understand stops us before a new
    // identity is minted.
    let node_id = this_node_id(&dir)?;
    let workgroup = Workgroup::create(&dir, name, device_name, &node_id)?;
    println!(
        "created workgroup {} ({}); this device is {} ({})",
        workgroup.name,
        workgroup.id,
        device_name,
        workgroup.this_device(&node_id)?.id
    );
    Ok(0)
}

/// Show the workgroup this host belongs to.
fn workgroup_list() -> Result<i32> {
    let dir = BridgeDir::open()?;
    match Workgroup::open(&dir)? {
        Some(workgroup) => {
            println!("{} ({})", workgroup.name, workgroup.id);
            Ok(0)
        }
        None => {
            println!("this host has not joined a workgroup");
            Ok(1)
        }
    }
}

/// List the workspaces this host serves.
///
/// Read-only by design (spec §1): the bridge knows what exists, and the app that owns a
/// workspace decides what this host keeps. The workgroup-wide list arrives with the workgroup
/// workspace itself; until then this is what the bridge's routing table holds.
async fn workspace_list(version: &str) -> Result<i32> {
    let Some(client) = connect(version).await? else {
        println!("no sapphire-bridge is running");
        return Ok(1);
    };
    let status = client.status().await?;
    if status.routes.is_empty() {
        println!("no workspaces are registered on this host");
        return Ok(0);
    }
    for route in status.routes {
        println!(
            "{} {} {}{}",
            route.workspace_id,
            route.app_name,
            route.root.display(),
            if route.owner_online { " (online)" } else { "" }
        );
    }
    Ok(0)
}

/// This host's node id, from `node.key`, creating the key if this is the first time.
#[cfg(feature = "node")]
fn this_node_id(dir: &BridgeDir) -> Result<String> {
    Ok(crate::iroh::load_or_create_node_id(&dir.node_key())?)
}

/// Without the `node` feature there is no key to derive a node id from.
#[cfg(not(feature = "node"))]
fn this_node_id(_dir: &BridgeDir) -> Result<String> {
    Err(Error::Config(
        "this build has no peer transport; rebuild sapphire-bridge with the `node` feature"
            .to_owned(),
    ))
}

/// A controlled environment for the CLI tests that read or set one.
#[cfg(test)]
pub(crate) mod test_env {
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The environment variables these tests set are process-global, and `cargo test`
    /// runs a binary's tests in parallel: two tests setting them would race, and one
    /// reading another test's directory would pass by luck until it does not. One lock
    /// serializes every test that touches them — not just the ones in this file: anything
    /// anywhere in this crate that reads or sets `SAPPHIRE_RUNTIME_DIR` or
    /// [`crate::dir::BRIDGE_DIR_ENV`] directly must hold it too (see [`lock`]), or it can
    /// still race one of these (issue #165 — `dir::tests::
    /// the_environment_variable_replaces_the_whole_path` did exactly that, unguarded,
    /// reproducing a failure here 20 times out of 20 run alongside it).
    static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    /// Distinguishes the directories two concurrent tests may set, so a set after this
    /// test's window is never confused with this test's.
    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// Hold this for the duration of any test elsewhere in the crate that reads or sets
    /// `SAPPHIRE_RUNTIME_DIR` or [`crate::dir::BRIDGE_DIR_ENV`] directly, without going
    /// through [`with_dirs`]. These are the same process-global variables [`with_dirs`]
    /// serializes access to, and a test outside this module is exactly as able to race one
    /// of its tests as two of its own tests would be able to race each other.
    pub(crate) async fn lock() -> tokio::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().await
    }

    /// Run `body` with both directories pointed inside `tmp`, and alone.
    ///
    /// Returns what `body` returned. The directories stay set until the body ends, and no
    /// other env-touching test can run while it does.
    pub(crate) async fn with_dirs<T, F>(
        tmp: &std::path::Path,
        body: impl FnOnce(std::path::PathBuf) -> F,
    ) -> T
    where
        F: std::future::Future<Output = T>,
    {
        let _guard = ENV_LOCK.lock().await;
        let token = COUNTER.fetch_add(1, Ordering::Relaxed);
        // SAFETY: no other thread reads the environment while the lock is held.
        unsafe {
            std::env::set_var("SAPPHIRE_RUNTIME_DIR", tmp);
            std::env::set_var(
                crate::dir::BRIDGE_DIR_ENV,
                tmp.join(format!("bridge-{token}")),
            );
        }
        let value = body(tmp.join(format!("bridge-{token}"))).await;
        unsafe {
            std::env::remove_var("SAPPHIRE_RUNTIME_DIR");
            std::env::remove_var(crate::dir::BRIDGE_DIR_ENV);
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Probe {
        #[command(subcommand)]
        command: BridgeCommand,
    }

    #[test]
    fn the_subcommands_parse() {
        for args in [
            vec!["b", "serve"],
            vec!["b", "status"],
            vec!["b", "device", "list"],
            vec!["b", "device", "retire", "phone"],
            vec![
                "b",
                "workgroup",
                "create",
                "home",
                "--device-name",
                "laptop",
            ],
            vec!["b", "workgroup", "list"],
            vec!["b", "workspace", "list"],
            vec!["b", "service", "install"],
            vec!["b", "log", "--lines", "50"],
            vec!["b", "restart"],
            vec!["b", "config", "set", "net.discovery=false", "--restart"],
            vec!["b", "config", "unset", "net.discovery", "--restart"],
        ] {
            assert!(Probe::try_parse_from(&args).is_ok(), "{args:?}");
        }
    }

    #[test]
    fn bare_invocation_prints_the_help() {
        // `sapphire-bridge` with no subcommand prints the help instead of starting the
        // bridge; starting it takes an explicit `serve`. main.rs expresses it the same way.
        #[derive(Parser)]
        #[command(arg_required_else_help = true)]
        struct Bare {
            #[command(subcommand)]
            command: BridgeCommand,
        }
        let err = Bare::try_parse_from(["b"]).err().unwrap();
        assert_eq!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        assert!(matches!(
            Bare::try_parse_from(["b", "serve"]).unwrap().command,
            BridgeCommand::Serve
        ));
    }

    #[test]
    fn the_renamed_commands_have_no_aliases() {
        // Decision 9: cut over, no aliases. `run` and `forget` are gone as spellings.
        assert!(Probe::try_parse_from(["b", "run"]).is_err());
        assert!(Probe::try_parse_from(["b", "device", "forget", "phone"]).is_err());
    }

    #[test]
    fn there_is_no_way_to_place_a_workspace_from_here() {
        // Placing a workspace on this host is the owning application's business (spec §1).
        for args in [
            vec!["b", "workspace", "map", "notes", "/tmp/x"],
            vec!["b", "workspace", "init"],
            vec!["b", "workspace", "init", "--sync"],
        ] {
            assert!(Probe::try_parse_from(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn there_is_no_stop_command() {
        // Decision 4: starting and stopping the daemon is the service manager's business.
        assert!(Probe::try_parse_from(["b", "stop"]).is_err());
    }

    #[test]
    fn the_log_subcommand_parses() {
        assert!(Probe::try_parse_from(["b", "log"]).is_ok());
        assert!(Probe::try_parse_from(["b", "log", "--follow"]).is_ok());
        assert!(Probe::try_parse_from(["b", "log", "--lines", "50"]).is_ok());
    }

    #[test]
    fn there_is_no_separate_pair_command() {
        // Pairing is `device invite` and `workgroup join`; a `pair` tree would be a second
        // spelling of the same two commands.
        assert!(Probe::try_parse_from(["b", "pair", "create"]).is_err());
    }

    #[tokio::test]
    async fn status_against_no_bridge_exits_non_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let code = test_env::with_dirs(tmp.path(), |bridge| async move {
            BridgeDir::at(bridge).unwrap();
            BridgeCommand::Status.dispatch("0.0.0").await.unwrap()
        })
        .await;
        assert_eq!(code, 1);
    }

    #[tokio::test]
    async fn restart_against_no_bridge_exits_non_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let code = test_env::with_dirs(tmp.path(), |bridge| async move {
            BridgeDir::at(bridge).unwrap();
            BridgeCommand::Restart.dispatch("0.0.0").await.unwrap()
        })
        .await;
        assert_eq!(code, 1);
    }
}

#[cfg(test)]
mod status_fallback_tests {
    use super::*;
    use crate::status::PeerStatus;
    use grain_id::GrainId;
    use jiff::Timestamp;

    #[tokio::test]
    async fn priority_set_without_a_bridge_edits_the_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        test_env::with_dirs(tmp.path(), |bridge| async move {
            let dir = BridgeDir::at(bridge).unwrap();
            Workgroup::create(&dir, "home", "desk", "aaaa").unwrap();
            let code = device_priority("0.0.0", "desk", Some(0)).await.unwrap();
            assert_eq!(code, 0);
            let wg = Workgroup::open(&dir).unwrap().unwrap();
            assert_eq!(wg.this_device("aaaa").unwrap().priority, 0);
            // Showing it needs no bridge either, and succeeds.
            assert_eq!(device_priority("0.0.0", "desk", None).await.unwrap(), 0);
        })
        .await;
    }

    #[test]
    fn the_priority_subcommand_parses() {
        use clap::Parser;
        #[derive(Parser)]
        struct P {
            #[command(subcommand)]
            c: BridgeCommand,
        }
        assert!(P::try_parse_from(["b", "device", "priority", "desk"]).is_ok());
        assert!(P::try_parse_from(["b", "device", "priority", "desk", "7"]).is_ok());
        assert!(P::try_parse_from(["b", "device", "priority", "desk", "256"]).is_err());
    }

    #[tokio::test]
    async fn status_without_a_bridge_reports_the_last_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let code = test_env::with_dirs(tmp.path(), |bridge| async move {
            let dir = BridgeDir::at(bridge).unwrap();
            // The bridge stopped after writing this.
            let stopped = crate::status::StatusFile {
                version: "0.14.0".into(),
                pid: std::process::id(),
                started_at: Timestamp::now(),
                node_id: "aaaa".into(),
                workgroup: Some(sapphire_bridge_api::WorkgroupStatus {
                    workgroup_id: GrainId::random(),
                    name: "home".into(),
                    devices: 1,
                }),
                peers: vec![PeerStatus {
                    device_id: GrainId::random(),
                    name: "phone".into(),
                    node_id: String::new(),
                    connected: false,
                    last_seen: None,
                    last_error: None,
                }],
                routes: vec![],
                embedding: Some(sapphire_bridge_api::EmbedInfoResult {
                    enabled: true,
                    model: Some(sapphire_bridge_api::EmbedModelInfo {
                        model: "all-minilm".into(),
                        dimension: 384,
                        template_version: 1,
                        revision: None,
                        max_tokens: None,
                        images: false,
                    }),
                    loaded: true,
                    note: None,
                }),
                relays: vec![],
            };
            std::fs::write(
                dir.status_json(),
                serde_json::to_string_pretty(&stopped).unwrap(),
            )
            .unwrap();

            // The fallback report carries the embedding the snapshot recorded, so a
            // stopped bridge still says what it was embedding.
            let report = read_status_report().unwrap().expect("the snapshot");
            assert!(report.stale);
            let embedding = report.status.embedding.expect("an embedding line");
            assert!(embedding.enabled);
            assert_eq!(embedding.model.expect("a model").dimension, 384);

            BridgeCommand::Status.dispatch("0.0.0").await.unwrap()
        })
        .await;
        assert_eq!(code, 0, "a stopped bridge still has a story worth telling");
    }

    #[test]
    fn the_embedding_line_names_the_model_dimension_and_loaded_state() {
        use sapphire_bridge_api::{EmbedInfoResult, EmbedModelInfo};

        assert_eq!(
            embedding_line(&EmbedInfoResult::default()),
            "embedding disabled"
        );

        let enabled = EmbedInfoResult {
            enabled: true,
            model: Some(EmbedModelInfo {
                model: "all-minilm".into(),
                dimension: 384,
                template_version: 1,
                revision: None,
                max_tokens: None,
                images: false,
            }),
            loaded: true,
            note: None,
        };
        assert_eq!(
            embedding_line(&enabled),
            "embedding all-minilm (384 dimension(s)), loaded"
        );

        // A model that is enabled but not yet in memory says so.
        let cold = EmbedInfoResult {
            loaded: false,
            ..enabled
        };
        assert_eq!(
            embedding_line(&cold),
            "embedding all-minilm (384 dimension(s)), not loaded"
        );
    }

    #[tokio::test]
    async fn status_without_a_bridge_or_a_snapshot_exits_non_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let code = test_env::with_dirs(tmp.path(), |bridge| async move {
            BridgeDir::at(bridge).unwrap();
            BridgeCommand::Status.dispatch("0.0.0").await.unwrap()
        })
        .await;
        assert_eq!(code, 1, "nothing to report is nothing to report");
    }
}

#[cfg(test)]
mod pairing_cli_tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Probe {
        #[command(subcommand)]
        command: BridgeCommand,
    }

    #[test]
    fn the_pairing_subcommands_parse() {
        for args in [
            vec!["b", "device", "invite", "--name", "phone"],
            vec!["b", "device", "invite", "--name", "phone", "--ttl", "300"],
            vec!["b", "workgroup", "join", "sapphire:ABCDEF"],
            vec![
                "b",
                "workgroup",
                "join",
                "sapphire:ABCDEF",
                "--device-name",
                "phone",
            ],
        ] {
            assert!(Probe::try_parse_from(&args).is_ok(), "{args:?}");
        }
    }

    #[test]
    fn an_invite_needs_a_name() {
        assert!(Probe::try_parse_from(["b", "device", "invite"]).is_err());
    }

    #[test]
    fn a_join_needs_a_ticket() {
        assert!(Probe::try_parse_from(["b", "workgroup", "join"]).is_err());
    }

    #[tokio::test]
    async fn joining_without_a_running_bridge_says_so_rather_than_starting_one() {
        let tmp = tempfile::tempdir().unwrap();
        let result = test_env::with_dirs(tmp.path(), |bridge| async move {
            BridgeDir::at(bridge).unwrap();
            BridgeCommand::Workgroup(WorkgroupCommand::Join {
                ticket: "sapphire:ABCDEF".into(),
                device_name: Some("phone".into()),
            })
            .dispatch("0.0.0")
            .await
        })
        .await;

        match result {
            Ok(code) => assert_eq!(code, 1, "a missing bridge is a non-zero exit, not a panic"),
            Err(err) => assert!(
                !err.to_string().contains("panic"),
                "it must fail with a message, not a panic: {err}"
            ),
        }
    }

    #[test]
    fn a_ttl_is_read_as_seconds() {
        let parsed =
            Probe::try_parse_from(["b", "device", "invite", "--name", "p", "--ttl", "90"]).unwrap();
        match parsed.command {
            BridgeCommand::Device(DeviceCommand::Invite { ttl, .. }) => {
                assert_eq!(ttl, Some(90));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_bridge_service_subcommands_parse() {
        for args in [
            vec!["b", "service", "install"],
            vec!["b", "service", "uninstall"],
            vec!["b", "service", "status"],
        ] {
            assert!(Probe::try_parse_from(&args).is_ok(), "{args:?}");
        }
    }

    #[test]
    fn offline_set_writes_the_files_and_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = BridgeDir::at(tmp.path().to_path_buf()).unwrap();
        let command = |args: &[&str]| {
            let mut argv = vec!["b", "config"];
            argv.extend_from_slice(args);
            match Probe::try_parse_from(argv).unwrap().command {
                BridgeCommand::Config(c) => c,
                _ => panic!("not a config command"),
            }
        };
        let printed = config_offline(&dir, command(&["set", "net.discovery=false"])).unwrap();
        assert_eq!(printed.code, 0);
        assert_eq!(
            printed.out,
            ["the bridge is not running; it applies these settings when it starts"]
        );
        assert!(printed.err.is_empty());
        let text = std::fs::read_to_string(dir.config_toml()).unwrap();
        assert!(
            text.contains("[net]") && text.contains("discovery = false"),
            "{text}"
        );

        let printed = config_offline(&dir, command(&["get", "net.discovery"])).unwrap();
        assert_eq!(printed.out, ["net.discovery = false"]);
        // `$(sapphire-bridge config get k)` must never capture an error as the value.
        let printed = config_offline(&dir, command(&["get", "net.nope"])).unwrap();
        assert_eq!(printed.code, 1);
        assert!(printed.out.is_empty(), "{:?}", printed.out);
        assert!(printed.err[0].contains("net.nope"), "{:?}", printed.err);

        let printed = config_offline(&dir, command(&["unset", "net.discovery"])).unwrap();
        assert_eq!(printed.out.len(), 1);
        let lines = config_offline(&dir, command(&["list", "--device"]))
            .unwrap()
            .out;
        assert!(
            !lines.iter().any(|l| l.starts_with("net.discovery")),
            "{lines:?}"
        );
    }

    #[test]
    fn offline_restart_flag_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = BridgeDir::at(tmp.path().to_path_buf()).unwrap();
        let before: Vec<_> = std::fs::read_dir(&dir.root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        for args in [
            vec!["b", "config", "set", "net.discovery=false", "--restart"],
            vec!["b", "config", "unset", "net.discovery", "--restart"],
        ] {
            let BridgeCommand::Config(command) = Probe::try_parse_from(&args).unwrap().command
            else {
                panic!("not a config command");
            };
            let printed = config_offline(&dir, command).unwrap();
            assert_eq!(printed.code, 1, "{args:?}");
            assert!(printed.out.is_empty(), "{args:?}");
            assert_eq!(
                printed.err,
                ["the bridge is not running; nothing to restart"]
            );
        }
        // Nothing was written: the check comes before the batch.
        assert!(!dir.config_toml().exists());
        let after: Vec<_> = std::fs::read_dir(&dir.root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(before, after);
    }

    #[test]
    fn offline_embedding_commands_write_the_files_and_set_replaces() {
        use sapphire_bridge_api::{
            ApiKey, EmbedModelSetParams, ModelSource, RemoteModel, Slot, SlotModel,
        };

        let tmp = tempfile::tempdir().unwrap();
        let dir = BridgeDir::at(tmp.path().to_path_buf()).unwrap();
        let set = |model: RemoteModel| {
            EmbedRequest::ModelSet(EmbedModelSetParams {
                slot: Slot::Remote,
                model: Some(SlotModel::Remote(model)),
            })
        };
        embedding_offline(
            &dir,
            set(RemoteModel {
                endpoint: "https://one.example".into(),
                model: "a".into(),
                dimension: 8,
            }),
        )
        .unwrap();
        let report = embedding_offline(
            &dir,
            set(RemoteModel {
                endpoint: "https://two.example".into(),
                model: "b".into(),
                dimension: 16,
            }),
        )
        .unwrap();
        assert_eq!(report.source, Some(ModelSource::Device));
        let remote = report.models.remote.unwrap();
        assert_eq!(
            (
                remote.endpoint.as_str(),
                remote.model.as_str(),
                remote.dimension
            ),
            ("https://two.example", "b", 16)
        );
        assert!(report.info.enabled);
        assert!(!report.info.loaded, "nothing runs offline");

        let report = embedding_offline(&dir, EmbedRequest::KeySet(ApiKey::new("k"))).unwrap();
        assert!(report.key_set);
        assert!(dir.embedding_key().is_file());
    }
}

#[cfg(test)]
mod service_spec_tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Probe {
        #[command(subcommand)]
        command: BridgeCommand,
    }

    #[test]
    fn the_bridge_service_spec_runs_the_bridge() {
        let spec = bridge_service_spec("0.0.0");
        assert_eq!(spec.args, vec!["serve".to_owned()]);
    }

    #[test]
    fn the_bridge_service_spec_retires_its_first_label() {
        let spec = bridge_service_spec("0.0.0");
        assert_eq!(
            spec.legacy_labels,
            ["net.fireturtle.sapphire.sapphire-bridge"]
        );
    }

    #[test]
    fn the_bridge_service_spec_names_the_bridge() {
        let spec = bridge_service_spec("0.0.0");
        assert_eq!(spec.app_name, "sapphire-bridge");
        assert!(
            !spec.description.is_empty(),
            "a unit with an empty Description= is a unit a reader cannot identify"
        );
    }
}
