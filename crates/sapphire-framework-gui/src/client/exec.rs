//! Carrying out one [`Command`].

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use sapphire_backend::protocol as proto;
use sapphire_bridge_api::{
    CONFIG_LIST, CONFIG_SCHEMA, CONFIG_SET, CONFIG_UNSET, ConfigEntry, ConfigFieldErrors,
    ConfigListParams, ConfigListResult, ConfigSchemaResult, ConfigSetParams, ConfigUnsetParams,
    ConfigWriteResult, Entry, Scope,
};
use sapphire_ipc::Client;

use super::conn::{Connections, drops_connection, unanswered};
use super::types::{ClientConfig, Command, CommandError, CommandOutput, ConfigState};

/// How long a restart may take, waiting for the server to come back included.
const RESTART_LIMIT: Duration = Duration::from_secs(45);

/// How long a restarted app server has to answer again.
const APP_RESTART_WAIT: Duration = Duration::from_secs(30);

/// How often a restart looks whether the app server is back.
const APP_RESTART_POLL: Duration = Duration::from_millis(200);

/// How long `command` may take.
fn limit(cfg: &ClientConfig, command: &Command) -> Duration {
    match command {
        // An install may wait on an elevation prompt a person has to answer.
        Command::ServiceInstall => cfg.install_timeout,
        // A join dials a peer and pairs, so it may take far longer than any other command.
        Command::WorkspaceJoin { .. } => cfg.command_timeout * 3,
        // A restart waits for the server to come back.
        Command::Restart => RESTART_LIMIT,
        _ => cfg.command_timeout,
    }
}

pub(crate) async fn execute(
    cfg: &ClientConfig,
    conns: &mut Connections,
    command: Command,
) -> Result<CommandOutput, CommandError> {
    let limit = limit(cfg, &command);
    let app = cfg.app.app_name;
    match command {
        Command::ServiceInstall => tokio::time::timeout(limit, install(cfg))
            .await
            .unwrap_or_else(|_| Err(unanswered("the app's service install", limit)))
            .map_err(CommandError::from),
        Command::Restart => match tokio::time::timeout(limit, restart_app(cfg, conns)).await {
            Ok(result) => result,
            Err(_) => {
                conns.drop_app();
                Err(unanswered(app, limit).into())
            }
        },
        command => {
            let result = tokio::time::timeout(limit, async {
                let Some(c) = conns.app(cfg).await? else {
                    return Ok(None);
                };
                run(&c, command).await.map(Some)
            })
            .await;
            match result {
                Ok(Ok(Some(out))) => Ok(out),
                Ok(Ok(None)) => Err(format!("the {app} server is not running").into()),
                Ok(Err(e)) => {
                    if drops_connection(&e) {
                        conns.drop_app();
                    }
                    Err(failure(e))
                }
                Err(_) => {
                    conns.drop_app();
                    Err(unanswered(app, limit).into())
                }
            }
        }
    }
}

/// Carry out one of the server's commands on `c`.
async fn run(c: &Client, command: Command) -> sapphire_ipc::Result<CommandOutput> {
    let none = serde_json::json!({});
    match command {
        Command::WorkspaceJoin {
            ticket,
            dir,
            device_name,
            claim,
        } => {
            let _: proto::SyncEnableResult = c
                .call(
                    proto::WORKSPACE_JOIN,
                    proto::WorkspaceJoinParams {
                        ticket,
                        dir,
                        device_name,
                        claim,
                    },
                )
                .await?;
        }
        Command::DeviceInvite { name, ttl_secs } => {
            let invited: proto::DeviceInviteResult = c
                .call(
                    proto::DEVICE_INVITE,
                    proto::DeviceInviteParams { name, ttl_secs },
                )
                .await?;
            return Ok(CommandOutput::Ticket(invited.ticket));
        }
        Command::DeviceRetire { selector } => {
            let _: proto::DeviceInfo = c
                .call(
                    proto::DEVICE_RETIRE,
                    proto::DeviceSetParams {
                        selector,
                        name: None,
                        priority: None,
                    },
                )
                .await?;
        }
        Command::DeviceRestore { selector } => {
            let _: proto::DeviceInfo = c
                .call(
                    proto::DEVICE_RESTORE,
                    proto::DeviceSetParams {
                        selector,
                        name: None,
                        priority: None,
                    },
                )
                .await?;
        }
        Command::DeviceRename { selector, name } => {
            let _: proto::DeviceInfo = c
                .call(
                    proto::DEVICE_SET,
                    proto::DeviceSetParams {
                        selector,
                        name: Some(name),
                        priority: None,
                    },
                )
                .await?;
        }
        Command::DevicePrioritySet { selector, priority } => {
            let _: proto::DeviceInfo = c
                .call(
                    proto::DEVICE_SET,
                    proto::DeviceSetParams {
                        selector,
                        name: None,
                        priority: Some(priority),
                    },
                )
                .await?;
        }
        Command::WorkspaceInit { dir, sync } => {
            let _: proto::WorkspaceInitResult = c
                .call(proto::WORKSPACE_INIT, proto::WorkspaceInitParams { dir })
                .await?;
            if sync {
                let _: proto::SyncEnableResult = c.call(proto::SYNC_ENABLE, &none).await?;
            }
        }
        Command::WorkspaceSelect { dir } => {
            let _: proto::CurrentWorkspace = c
                .call(
                    proto::WORKSPACE_SELECT,
                    proto::WorkspaceSelectParams { dir },
                )
                .await?;
        }
        Command::WorkspaceMove { dir } => {
            let _: proto::CurrentWorkspace = c
                .call(proto::WORKSPACE_MOVE, proto::WorkspaceMoveParams { dir })
                .await?;
        }
        Command::WorkspaceRemove { delete } => {
            let _: proto::Ack = c
                .call(
                    proto::WORKSPACE_REMOVE,
                    proto::WorkspaceRemoveParams { delete },
                )
                .await?;
        }
        Command::SyncEnable => {
            let _: proto::SyncEnableResult = c.call(proto::SYNC_ENABLE, &none).await?;
        }
        Command::SyncDisable => {
            let _: proto::Ack = c.call(proto::SYNC_DISABLE, &none).await?;
        }
        Command::ConfigLoad => return config_load(c).await.map(CommandOutput::Config),
        Command::ConfigWrite { scope, set, unset } => {
            return config_write(c, scope, set, unset)
                .await
                .map(CommandOutput::Written);
        }
        Command::ServiceInstall | Command::Restart => {
            unreachable!("execute carries these out itself")
        }
    }
    Ok(CommandOutput::Done)
}

/// The entries `config.list` gives for `scope`.
async fn config_list(c: &Client, scope: Option<Scope>) -> sapphire_ipc::Result<Vec<Entry>> {
    let listed: ConfigListResult = c.call(CONFIG_LIST, ConfigListParams { scope }).await?;
    Ok(listed.entries)
}

/// The settings: the schema, the effective values, and each scope's file — the workspace's
/// only when the server has one selected.
async fn config_load(c: &Client) -> sapphire_ipc::Result<ConfigState> {
    let current: proto::WorkspaceCurrentResult = c
        .call(proto::WORKSPACE_CURRENT, serde_json::json!({}))
        .await?;
    let schema: ConfigSchemaResult = c.call(CONFIG_SCHEMA, serde_json::json!({})).await?;
    let effective = config_list(c, None).await?;
    let mut by_scope =
        BTreeMap::from([(Scope::Device, config_list(c, Some(Scope::Device)).await?)]);
    if current.workspace.is_some() {
        by_scope.insert(
            Scope::Workspace,
            config_list(c, Some(Scope::Workspace)).await?,
        );
    }
    Ok(ConfigState {
        schema: schema.settings,
        effective,
        by_scope,
    })
}

/// `config.set` of `set` to `scope`, checked only with `dry_run`.
async fn config_set(
    c: &Client,
    scope: Scope,
    entries: Vec<ConfigEntry>,
    dry_run: bool,
) -> sapphire_ipc::Result<ConfigWriteResult> {
    c.call(
        CONFIG_SET,
        ConfigSetParams {
            scope: Some(scope),
            entries,
            dry_run,
        },
    )
    .await
}

/// `config.unset` of `keys` from `scope`, checked only with `dry_run`.
async fn config_unset(
    c: &Client,
    scope: Scope,
    keys: Vec<String>,
    dry_run: bool,
) -> sapphire_ipc::Result<ConfigWriteResult> {
    c.call(
        CONFIG_UNSET,
        ConfigUnsetParams {
            scope: Some(scope),
            keys,
            dry_run,
        },
    )
    .await
}

/// Write `set` and `unset` to `scope`: both checked first, so a batch the second would
/// reject writes nothing, then written in that order.
async fn config_write(
    c: &Client,
    scope: Scope,
    set: Vec<ConfigEntry>,
    unset: Vec<String>,
) -> sapphire_ipc::Result<ConfigWriteResult> {
    if !set.is_empty() {
        config_set(c, scope, set.clone(), true).await?;
    }
    if !unset.is_empty() {
        config_unset(c, scope, unset.clone(), true).await?;
    }
    let mut written = ConfigWriteResult::default();
    if !set.is_empty() {
        written = config_set(c, scope, set, false).await?;
    }
    if !unset.is_empty() {
        let removed = config_unset(c, scope, unset, false).await?;
        for key in removed.changed {
            if !written.changed.contains(&key) {
                written.changed.push(key);
            }
        }
        // Every key awaiting a restart, as of the later write.
        written.pending_restart = removed.pending_restart;
    }
    Ok(written)
}

/// Ask the app server to restart, wait for the connection that asked to close, and
/// reconnect until the new server answers `server.info`.
async fn restart_app(
    cfg: &ClientConfig,
    conns: &mut Connections,
) -> Result<CommandOutput, CommandError> {
    let app = cfg.app.app_name;
    let client: Arc<Client> = match conns.app(cfg).await {
        Ok(Some(client)) => client,
        Ok(None) => return Err(format!("the {app} server is not running").into()),
        Err(e) => {
            conns.drop_app();
            return Err(failure(e));
        }
    };
    let asked: sapphire_ipc::Result<proto::Ack> = client
        .call(proto::SERVER_RESTART, serde_json::json!({}))
        .await;
    if let Err(e) = asked {
        if drops_connection(&e) {
            conns.drop_app();
        }
        return Err(failure(e));
    }
    let came_back = async {
        client.closed().await;
        conns.drop_app();
        loop {
            if answers(cfg, conns).await {
                return;
            }
            tokio::time::sleep(APP_RESTART_POLL).await;
        }
    };
    if tokio::time::timeout(APP_RESTART_WAIT, came_back)
        .await
        .is_err()
    {
        conns.drop_app();
        return Err(format!(
            "the {app} server did not come back within {} s",
            APP_RESTART_WAIT.as_secs()
        )
        .into());
    }
    Ok(CommandOutput::Done)
}

/// Whether the app server answers `server.info` on the cached connection, making one if
/// needed; a failed attempt drops it, so the next one connects afresh.
async fn answers(cfg: &ClientConfig, conns: &mut Connections) -> bool {
    let answered = match conns.app(cfg).await {
        Ok(Some(c)) => c
            .call::<_, proto::StatusReport>(proto::SERVER_INFO, serde_json::json!({}))
            .await
            .is_ok(),
        _ => false,
    };
    if !answered {
        conns.drop_app();
    }
    answered
}

/// The error for a call that failed: its message, and the keys a rejected settings write
/// names.
fn failure(e: sapphire_ipc::Error) -> CommandError {
    let fields = match &e {
        sapphire_ipc::Error::Rpc(rpc) => ConfigFieldErrors::from_data(rpc.data.as_ref())
            .map(|errors| errors.fields)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    CommandError {
        message: e.to_string(),
        fields,
    }
}

/// Run `<exe> service install`. The CLI's own verb registers the CLI binary, which is what
/// the service manager must start.
async fn install(cfg: &ClientConfig) -> Result<CommandOutput, String> {
    let exe = &cfg.service_exes.app;
    let manual = format!("{} service install", exe.display());
    if !exe.is_file() {
        return Err(format!("{} was not found; run: {manual}", exe.display()));
    }
    let output = tokio::process::Command::new(exe)
        .args(["service", "install"])
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("{e}; run: {manual}"))?;
    if output.status.success() {
        Ok(CommandOutput::Done)
    } else {
        Err(install_failure(
            &String::from_utf8_lossy(&output.stderr),
            &String::from_utf8_lossy(&output.stdout),
            output.status.code(),
            &manual,
        ))
    }
}

/// The message for a failed `service install`: what it said on stderr, else on stdout,
/// else its exit status — never empty before the `; run:` hint.
fn install_failure(stderr: &str, stdout: &str, code: Option<i32>, manual: &str) -> String {
    let said = [stderr.trim(), stdout.trim()]
        .into_iter()
        .find(|s| !s.is_empty())
        .map(str::to_owned);
    let what = said.unwrap_or_else(|| match code {
        Some(code) => format!("exit status {code}"),
        None => "it was stopped by a signal".to_owned(),
    });
    format!("{what}; run: {manual}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::conn::tests::{config, holds_app, over_a_refusing_server};

    #[tokio::test]
    async fn a_refused_command_keeps_the_connection() {
        let cfg = config();
        let mut conns = over_a_refusing_server(&[proto::DEVICE_INVITE]).await;

        let invite = Command::DeviceInvite {
            name: "laptop".into(),
            ttl_secs: None,
        };
        let result = execute(&cfg, &mut conns, invite).await;
        assert!(
            matches!(&result, Err(e) if e.message.contains("the server said no")),
            "{result:?}"
        );
        assert!(
            holds_app(&conns),
            "the server answered: its connection is fine"
        );
    }

    #[test]
    fn an_install_gets_its_own_limit_and_a_join_three_times_the_command_limit() {
        let cfg = ClientConfig {
            command_timeout: Duration::from_secs(30),
            install_timeout: Duration::from_secs(300),
            ..config()
        };
        assert_eq!(
            limit(&cfg, &Command::ServiceInstall),
            Duration::from_secs(300)
        );
        let join = Command::WorkspaceJoin {
            ticket: "t".into(),
            dir: "/w".into(),
            device_name: None,
            claim: false,
        };
        assert_eq!(limit(&cfg, &join), Duration::from_secs(90));
        assert_eq!(limit(&cfg, &Command::SyncEnable), Duration::from_secs(30));
        assert_eq!(limit(&cfg, &Command::ConfigLoad), Duration::from_secs(30));
        assert_eq!(limit(&cfg, &Command::Restart), Duration::from_secs(45));
    }

    #[test]
    fn a_rejected_write_keeps_its_field_errors() {
        let fields = ConfigFieldErrors {
            fields: vec![sapphire_bridge_api::ConfigFieldError {
                key: "net.discovery".into(),
                message: "expected true or false".into(),
            }],
        };
        let rpc = sapphire_ipc::RpcError {
            data: Some(fields.to_data()),
            ..sapphire_ipc::RpcError::internal("invalid value for `net.discovery`")
        };
        let err = failure(sapphire_ipc::Error::Rpc(rpc));
        assert_eq!(err.fields, fields.fields);
        assert!(err.message.contains("net.discovery"), "{err:?}");

        let plain = failure(sapphire_ipc::Error::Rpc(sapphire_ipc::RpcError::internal(
            "no",
        )));
        assert!(plain.fields.is_empty(), "{plain:?}");
    }

    #[test]
    fn an_install_failure_prefers_stderr_then_stdout_then_the_status() {
        let manual = "x service install";
        assert_eq!(
            install_failure(" denied \n", "ignored", Some(1), manual),
            "denied; run: x service install"
        );
        assert_eq!(
            install_failure("  ", "need admin\n", Some(1), manual),
            "need admin; run: x service install"
        );
        assert_eq!(
            install_failure("", "", Some(3), manual),
            "exit status 3; run: x service install"
        );
        let killed = install_failure("", "", None, manual);
        assert!(!killed.starts_with(';'), "{killed}");
        assert!(killed.ends_with("; run: x service install"), "{killed}");
    }
}
