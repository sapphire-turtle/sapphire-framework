//! `<app> config` (#314): this application's settings, the framework's among them, by key.
//!
//! With the app server running, every command goes to it over the app connection
//! (`config.*`), and a write says whether the server awaits a restart; `--restart` restarts
//! it. With no server running, the command reads and writes this application's files
//! itself, with the same checks.
//!
//! See `docs/superpowers/specs/2026-10-22-app-settings-design.md`, "`<app> config`".

use std::sync::Arc;
use std::time::Duration;

use sapphire_backend::protocol as proto;
use sapphire_bridge_api::{
    CONFIG_GET, CONFIG_LIST, CONFIG_SCHEMA, CONFIG_SET, CONFIG_UNSET, ConfigGetParams,
    ConfigListParams, ConfigListResult, ConfigSchemaResult, ConfigSetParams, ConfigUnsetParams,
    ConfigWriteResult, Entry,
};
use sapphire_framework_settings::{Op, Registry, Scope, apply, get, list};
use sapphire_ipc::{ClientInfo, Endpoint};
use sapphire_workspace::AppContext;

use crate::error::{Error, Result};
use crate::settings::AppSettings;

/// `config …`: the settings, by key.
#[derive(Debug, clap::Subcommand)]
pub enum AppConfigCommand {
    /// List settings and their values.
    List {
        /// Which scope's file to list.
        #[command(flatten)]
        scope: AppScopeFlags,
        /// Say where each value comes from.
        #[arg(long)]
        show_origin: bool,
    },
    /// Show one setting.
    Get {
        /// The setting's key.
        key: String,
    },
    /// Set settings: `key=value`..., or one secret key alone (prompted, or `--stdin`).
    Set {
        /// `key=value` pairs; a secret's key is given alone.
        #[arg(required = true)]
        entries: Vec<String>,
        /// Which scope's file to write (default: each key's own).
        #[command(flatten)]
        scope: AppScopeFlags,
        /// Read a secret from standard input even on a terminal.
        #[arg(long)]
        stdin: bool,
        /// Restart this application's server afterwards if the change waits for it, and
        /// wait until it is back.
        #[arg(long)]
        restart: bool,
    },
    /// Remove settings (or every setting under a prefix), going back to the defaults.
    Unset {
        /// The keys, or prefixes of several keys.
        #[arg(required = true)]
        keys: Vec<String>,
        /// Which scope's file to remove from (default: each key's own).
        #[command(flatten)]
        scope: AppScopeFlags,
        /// Restart this application's server afterwards if the change waits for it, and
        /// wait until it is back.
        #[arg(long)]
        restart: bool,
    },
}

/// The scope flags of an application's `config`: at most one of them.
#[derive(Debug, Clone, Copy, clap::Args)]
pub struct AppScopeFlags {
    /// This device's file.
    #[arg(long, conflicts_with = "workspace")]
    device: bool,
    /// The selected workspace's file.
    #[arg(long)]
    workspace: bool,
}

impl AppScopeFlags {
    /// The scope the flags name; `None` when none is given.
    pub fn scope(&self) -> Option<Scope> {
        if self.device {
            Some(Scope::Device)
        } else if self.workspace {
            Some(Scope::Workspace)
        } else {
            None
        }
    }
}

/// How long `--restart` waits for the app server to answer again.
const RESTART_TIMEOUT: Duration = Duration::from_secs(30);

/// How often it looks.
const RESTART_POLL: Duration = Duration::from_millis(100);

/// `config …`: through the running server, or — when none runs — on this application's
/// files, with `owner`'s settings beside the framework's.
pub(super) async fn config<A: AppSettings + Clone>(
    ctx: &'static AppContext,
    owner: A,
    command: AppConfigCommand,
    version: &str,
) -> Result<i32> {
    let app = ctx.app_name;
    let Some(client) = super::try_connect_app(app, version).await? else {
        let printed = offline(ctx, Arc::new(owner), command)?;
        for line in printed.out {
            println!("{line}");
        }
        for line in printed.err {
            eprintln!("{line}");
        }
        return Ok(printed.code);
    };
    online(Arc::new(client), app, version, command).await
}

// ── online ──────────────────────────────────────────────────────────────────

/// A write's result, or — when the batch was rejected and its keys named — `None` after
/// printing the error and one `{key}: {message}` line per key.
fn rejected_batch<T>(result: sapphire_ipc::Result<T>) -> Option<sapphire_ipc::Result<T>> {
    if let Err(err @ sapphire_ipc::Error::Rpc(rpc)) = &result
        && let Some(fields) = sapphire_bridge_api::ConfigFieldErrors::from_data(rpc.data.as_ref())
    {
        eprintln!("{err}");
        for line in fields.lines() {
            eprintln!("{line}");
        }
        return None;
    }
    Some(result)
}

/// `config …` over `client`, the app server's connection.
async fn online(
    client: Arc<sapphire_ipc::Client>,
    app: &str,
    version: &str,
    command: AppConfigCommand,
) -> Result<i32> {
    let (written, restart) = match command {
        AppConfigCommand::List { scope, show_origin } => {
            let listed: ConfigListResult = client
                .call(
                    CONFIG_LIST,
                    ConfigListParams {
                        scope: scope.scope(),
                    },
                )
                .await?;
            for line in sapphire_bridge_api::describe_entries(&listed.entries, show_origin) {
                println!("{line}");
            }
            return Ok(0);
        }
        AppConfigCommand::Get { key } => {
            let entry: sapphire_ipc::Result<Entry> =
                client.call(CONFIG_GET, ConfigGetParams { key }).await;
            match entry {
                Ok(entry) => {
                    for line in sapphire_bridge_api::describe_entries(&[entry], false) {
                        println!("{line}");
                    }
                    return Ok(0);
                }
                // On stderr: `$(<app> config get k)` must not take it for the value.
                Err(err) => {
                    eprintln!("{err}");
                    return Ok(1);
                }
            }
        }
        AppConfigCommand::Set {
            entries,
            scope,
            stdin,
            restart,
        } => {
            let schema: ConfigSchemaResult =
                client.call(CONFIG_SCHEMA, serde_json::json!({})).await?;
            let entries = sapphire_bridge_api::parse_entries(&schema.settings, &entries, stdin)
                .map_err(Error::Config)?;
            let result: sapphire_ipc::Result<ConfigWriteResult> = client
                .call(
                    CONFIG_SET,
                    ConfigSetParams {
                        scope: scope.scope(),
                        entries,
                        dry_run: false,
                    },
                )
                .await;
            let Some(result) = rejected_batch(result) else {
                return Ok(1);
            };
            (result?, restart)
        }
        AppConfigCommand::Unset {
            keys,
            scope,
            restart,
        } => {
            let result: sapphire_ipc::Result<ConfigWriteResult> = client
                .call(
                    CONFIG_UNSET,
                    ConfigUnsetParams {
                        scope: scope.scope(),
                        keys,
                        dry_run: false,
                    },
                )
                .await;
            let Some(result) = rejected_batch(result) else {
                return Ok(1);
            };
            (result?, restart)
        }
    };

    let waits = !written.pending_restart.is_empty();
    if !restart {
        if waits {
            println!("restart required: {app} server");
        }
        return Ok(0);
    }
    if !waits {
        println!("nothing awaits a restart");
        return Ok(0);
    }
    restart_app_server(&client, app, version).await?;
    println!("the {app} server restarted");
    Ok(0)
}

/// Ask the app server `client` is connected to to restart, and wait until it is back.
///
/// "Back" is two facts in order: the connection that asked has closed — the old server
/// stopped serving it — and a new connection to the endpoint answers `server.info`.
async fn restart_app_server(client: &sapphire_ipc::Client, app: &str, version: &str) -> Result<()> {
    let _: proto::Ack = client
        .call(proto::SERVER_RESTART, serde_json::json!({}))
        .await?;
    let endpoint = Endpoint::for_app(app)?;
    let came_back = async {
        client.closed().await;
        loop {
            if answers(&endpoint, app, version).await {
                return;
            }
            tokio::time::sleep(RESTART_POLL).await;
        }
    };
    tokio::time::timeout(RESTART_TIMEOUT, came_back)
        .await
        .map_err(|_| {
            Error::Config(format!(
                "the {app} server did not come back within {} s",
                RESTART_TIMEOUT.as_secs()
            ))
        })
}

/// Whether the server at `endpoint` answers `server.info` on a new connection.
async fn answers(endpoint: &Endpoint, app: &str, version: &str) -> bool {
    let info = ClientInfo {
        kind: "cli".to_owned(),
        version: version.to_owned(),
        api: proto::API_VERSION,
        app_api: None,
        pid: std::process::id(),
    };
    let Ok(Some((client, _))) = sapphire_ipc::connect_or_absent(endpoint, app, info).await else {
        return false;
    };
    client
        .call::<_, proto::StatusReport>(proto::SERVER_INFO, serde_json::json!({}))
        .await
        .is_ok()
}

// ── offline ─────────────────────────────────────────────────────────────────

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

/// Carry out `command` on `ctx`'s application's files, with `owner`'s settings beside the
/// framework's: what to print, and the exit code.
///
/// The files are opened as the server opens them — `server.toml` migrated first — but the
/// checks a starting server runs do not stop the command, so it can repair a file the
/// server refuses: `list` and `get` answer and add the checks' error as a warning, and a
/// write is accepted when the edited files pass the owners' checks. A file that does not
/// parse at all is an error naming it.
fn offline(
    ctx: &'static AppContext,
    owner: Arc<dyn AppSettings>,
    command: AppConfigCommand,
) -> Result<Printed> {
    let app = ctx.app_name;
    // Checked before anything is written: the user asked for a restart, and a write that
    // took effect with none would be a surprise.
    if let AppConfigCommand::Set { restart: true, .. }
    | AppConfigCommand::Unset { restart: true, .. } = command
    {
        return Ok(Printed::failed(format!(
            "the {app} server is not running; nothing to restart"
        )));
    }
    let (reg, checked) = crate::settings::open_unchecked(ctx, owner)?;
    let reg = &reg;
    // Read-only commands answer anyway, saying what a starting server would refuse.
    let warning = match (&command, checked) {
        (AppConfigCommand::List { .. } | AppConfigCommand::Get { .. }, Err(e)) => {
            Some(format!("warning: the {app} server would not start: {e}"))
        }
        _ => None,
    };
    let warned = |mut printed: Printed| {
        printed.err.splice(0..0, warning.clone());
        printed
    };
    let unknown = |key: &str| Printed::failed(format!("unknown setting {key}"));
    let written = || {
        Ok(Printed::ok(vec![format!(
            "the {app} server is not running; it applies these settings when it starts"
        )]))
    };
    match command {
        AppConfigCommand::List { scope, show_origin } => {
            let entries = list(reg, scope.scope(), None)?;
            let out = sapphire_bridge_api::describe_entries(&entries, show_origin);
            Ok(warned(Printed::ok(out)))
        }
        AppConfigCommand::Get { key } => {
            if reg.def(&key).is_err() {
                return Ok(warned(unknown(&key)));
            }
            Ok(warned(match get(reg, &key) {
                Ok(entry) => Printed::ok(sapphire_bridge_api::describe_entries(&[entry], false)),
                Err(err) => Printed::failed(err.to_string()),
            }))
        }
        AppConfigCommand::Set {
            entries,
            scope,
            stdin,
            restart: _,
        } => {
            let keys = entries
                .iter()
                .map(|e| e.split_once('=').map_or(e.as_str(), |(key, _)| key));
            if let Some(key) = keys.into_iter().find(|key| !own(reg, key)) {
                return Ok(unknown(key));
            }
            let entries = sapphire_bridge_api::parse_entries(&reg.schema(), &entries, stdin)
                .map_err(Error::Config)?;
            let ops = entries
                .into_iter()
                .map(|e| Op::Set {
                    key: e.key,
                    value: e.value,
                })
                .collect();
            apply(reg, scope.scope(), ops)?;
            written()
        }
        AppConfigCommand::Unset { keys, scope, .. } => {
            if let Some(key) = keys.iter().find(|key| !own(reg, key)) {
                return Ok(unknown(key));
            }
            let ops = keys.into_iter().map(|key| Op::Unset { key }).collect();
            apply(reg, scope.scope(), ops)?;
            written()
        }
    }
}

/// Whether `key` is this server's: a key its registry knows, or a prefix of keys it knows.
fn own(reg: &Registry, key: &str) -> bool {
    reg.def(key).is_ok() || !reg.under(key).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Probe {
        #[command(subcommand)]
        command: AppConfigCommand,
    }

    fn parse(args: &[&str]) -> std::result::Result<AppConfigCommand, clap::Error> {
        Probe::try_parse_from(std::iter::once("config").chain(args.iter().copied()))
            .map(|p| p.command)
    }

    #[test]
    fn each_scope_flag_names_its_scope() {
        for (flag, scope) in [
            ("--device", Some(Scope::Device)),
            ("--workspace", Some(Scope::Workspace)),
        ] {
            let AppConfigCommand::List { scope: flags, .. } = parse(&["list", flag]).unwrap()
            else {
                panic!("not list");
            };
            assert_eq!(flags.scope(), scope, "{flag}");
        }
        let AppConfigCommand::List { scope, .. } = parse(&["list"]).unwrap() else {
            panic!("not list");
        };
        assert_eq!(scope.scope(), None);
    }

    #[test]
    fn the_scope_flags_exclude_each_other() {
        assert!(parse(&["list", "--device", "--workspace"]).is_err());
        // The workgroup's file went with the bridge (#442).
        assert!(parse(&["list", "--workgroup"]).is_err());
    }

    #[test]
    fn set_and_unset_take_restart() {
        assert!(matches!(
            parse(&["set", "a.b=1", "--restart", "--workspace"]).unwrap(),
            AppConfigCommand::Set { restart: true, .. }
        ));
        assert!(matches!(
            parse(&["unset", "a.b", "--restart"]).unwrap(),
            AppConfigCommand::Unset { restart: true, .. }
        ));
        assert!(parse(&["set"]).is_err(), "set needs an entry");
    }
}
