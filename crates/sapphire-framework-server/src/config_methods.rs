//! `config.*` on the app server (#314): its settings, the framework's and the
//! application's, in [`Settings`].
//!
//! - `config.schema`: every definition.
//! - `config.list`: every key's effective value, or what one scope's file holds.
//! - `config.get`: one key.
//! - `config.set` / `config.unset`: a batch, checked whole before anything is written; with
//!   `dry_run`, only checked.
//!
//! Since the bridge's settings moved here (#442), the server is the only owner: nothing is
//! asked of the bridge. Values are never logged: only the method and the outcome.
//!
//! See `docs/superpowers/specs/2026-10-22-app-settings-design.md`, "`config.*` on the app
//! server".

use std::future::Future;
use std::sync::Arc;

use sapphire_bridge_api::{
    CONFIG_GET, CONFIG_LIST, CONFIG_SCHEMA, CONFIG_SET, CONFIG_UNSET, ConfigEntry, ConfigGetParams,
    ConfigListParams, ConfigListResult, ConfigSchemaResult, ConfigSetParams, ConfigUnsetParams,
    ConfigWriteResult,
};
use sapphire_framework_settings::{Entry, Op, Scope};
use sapphire_ipc::{Router, RpcError};
use serde_json::Value;

use crate::settings::Settings;

/// What answers `config.*`.
struct Config {
    settings: Settings,
    /// Held across a whole batch, check and write, so two batches never interleave.
    writing: tokio::sync::Mutex<()>,
}

/// `router` with `config.schema`, `config.list`, `config.get`, `config.set` and
/// `config.unset` answered from `settings`.
pub(crate) fn routes(router: Router, settings: Settings) -> Router {
    let config = Arc::new(Config {
        settings,
        writing: tokio::sync::Mutex::new(()),
    });
    let router = answer(router, &config, CONFIG_SCHEMA, |config, _| async move {
        encode(ConfigSchemaResult {
            settings: config.settings.registry().schema(),
        })
    });
    let router = answer(router, &config, CONFIG_LIST, |config, params| async move {
        let params: ConfigListParams = parse(params, CONFIG_LIST)?;
        encode(ConfigListResult {
            entries: config.list(params.scope).map_err(failed)?,
        })
    });
    let router = answer(router, &config, CONFIG_GET, |config, params| async move {
        let params: ConfigGetParams = parse(params, CONFIG_GET)?;
        encode(config.get(&params.key)?)
    });
    let router = answer(router, &config, CONFIG_SET, |config, params| async move {
        let params: ConfigSetParams = parse(params, CONFIG_SET)?;
        encode(
            config
                .write(params.scope, Batch::Set(params.entries), params.dry_run)
                .await?,
        )
    });
    answer(router, &config, CONFIG_UNSET, |config, params| async move {
        let params: ConfigUnsetParams = parse(params, CONFIG_UNSET)?;
        encode(
            config
                .write(params.scope, Batch::Unset(params.keys), params.dry_run)
                .await?,
        )
    })
}

/// `router` with `method` answered by `f`, logging the method and the outcome only.
fn answer<F, Fut>(router: Router, config: &Arc<Config>, method: &'static str, f: F) -> Router
where
    F: Fn(Arc<Config>, Value) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Value, RpcError>> + Send + 'static,
{
    let config = Arc::clone(config);
    let f = Arc::new(f);
    router.method(method, move |ctx| {
        let result = f(Arc::clone(&config), ctx.params);
        async move {
            let result = result.await;
            match &result {
                Ok(_) => tracing::debug!(method, outcome = "ok", "answered a config call"),
                Err(e) => tracing::debug!(method, outcome = e.code, "answered a config call"),
            }
            result
        }
    })
}

/// A `config.set` or `config.unset` batch.
enum Batch {
    Set(Vec<ConfigEntry>),
    Unset(Vec<String>),
}

impl Batch {
    /// The batch as the settings store's ops.
    fn ops(self) -> Vec<Op> {
        match self {
            Batch::Set(entries) => entries
                .into_iter()
                .map(|e| Op::Set {
                    key: e.key,
                    value: e.value,
                })
                .collect(),
            Batch::Unset(keys) => keys.into_iter().map(|key| Op::Unset { key }).collect(),
        }
    }
}

impl Config {
    /// `config.get`, through `list`, which alone marks a pending restart.
    fn get(&self, key: &str) -> Result<Entry, RpcError> {
        let entry =
            sapphire_framework_settings::get(self.settings.registry(), key).map_err(failed)?;
        Ok(self
            .list(None)
            .map_err(failed)?
            .into_iter()
            .find(|e| e.key == key)
            .unwrap_or(entry))
    }

    /// `config.set` / `config.unset`: the batch checked, then written. With `dry_run`, only
    /// checked.
    async fn write(
        &self,
        scope: Option<Scope>,
        batch: Batch,
        dry_run: bool,
    ) -> Result<ConfigWriteResult, RpcError> {
        let _one = self.writing.lock().await;
        let reg = self.settings.registry();
        let ops = batch.ops();
        let changed = if dry_run {
            sapphire_framework_settings::check(reg, scope, ops)
                .map_err(failed)?
                .keys
        } else {
            let applied = sapphire_framework_settings::apply(reg, scope, ops).map_err(failed)?;
            if self.settings.refresh().is_err() {
                // The error may quote the file; the write itself succeeded.
                tracing::warn!("could not read the settings back after a write");
            }
            applied.keys
        };
        let pending_restart = self
            .list(None)
            .map_err(failed)?
            .into_iter()
            .filter(|e| e.pending_restart)
            .map(|e| e.key)
            .collect();
        Ok(ConfigWriteResult {
            changed,
            pending_restart,
        })
    }

    /// The entries, restart keys changed since the server started marked.
    fn list(&self, scope: Option<Scope>) -> sapphire_framework_settings::Result<Vec<Entry>> {
        sapphire_framework_settings::list(
            self.settings.registry(),
            scope,
            Some(self.settings.start()),
        )
    }
}

/// A settings failure, as the error that carries it back. The message is the client's to
/// read; it is never logged.
/// The keys it names travel as the error's `data`.
fn failed(err: sapphire_framework_settings::Error) -> RpcError {
    let mut rpc = RpcError::internal(err.to_string());
    let fields = err.field_errors();
    if !fields.is_empty() {
        rpc.data = Some(sapphire_bridge_api::ConfigFieldErrors { fields }.to_data());
    }
    rpc
}

/// A method's parameters, or the error that says they are malformed.
fn parse<T: serde::de::DeserializeOwned>(params: Value, method: &str) -> Result<T, RpcError> {
    serde_json::from_value(params)
        .map_err(|e| RpcError::invalid_params(format!("malformed {method}: {e}")))
}

fn encode<T: serde::Serialize>(value: T) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|e| RpcError::internal(e.to_string()))
}
