//! The current workspace's device ledger: `device.*` over IPC, and the `device` CLI.
//!
//! The ledger is `{root}/.{app}/devices/`, synced with the workspace (#442). Listing,
//! retiring, restoring and setting a record are edits of those files, so they work with no
//! server running too. Inviting needs the server: a ticket names the address of the endpoint
//! that will answer the pairing.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sapphire_backend::protocol as proto;
use sapphire_ipc::{Router, RpcError};
use sapphire_registry::{Device, Devices};
use sapphire_workspace::AppContext;

use crate::current::Current;
use crate::error::{Error, Result};
use crate::handlers::rpc_error;
use crate::sync::node::devices_dir;

/// How long a ticket works when the inviter does not say.
pub const DEFAULT_INVITE_TTL: Duration = Duration::from_secs(10 * 60);

/// `device` as the API reports it.
fn info(device: &Device, own_node: Option<&str>) -> proto::DeviceInfo {
    proto::DeviceInfo {
        device_id: device.id,
        name: device.name.clone(),
        node_id: device.node_id.clone(),
        priority: device.priority,
        retired_at: device.retired_at.map(|t| t.to_string()),
        this_device: own_node.is_some() && device.node_id.as_deref() == own_node,
    }
}

fn open(ctx: &AppContext, root: &Path) -> Result<Devices> {
    let dir = devices_dir(ctx, root);
    if !dir.is_dir() {
        return Err(Error::NotSynced);
    }
    Devices::open(&dir).map_err(|e| Error::Peer(sapphire_framework_net::Error::Registry(e)))
}

fn registry(err: sapphire_registry::Error) -> Error {
    Error::Peer(sapphire_framework_net::Error::Registry(err))
}

/// Every record of the ledger at `root`. `own_node` marks this device's, when known.
pub fn list(
    ctx: &AppContext,
    root: &Path,
    own_node: Option<&str>,
) -> Result<Vec<proto::DeviceInfo>> {
    Ok(open(ctx, root)?
        .entries()
        .iter()
        .map(|d| info(d, own_node))
        .collect())
}

/// Retire the device `selector` names, unless it is this one: retiring itself would lock
/// this device out of the workspace, which no one means from a device list.
pub fn retire(
    ctx: &AppContext,
    root: &Path,
    selector: &str,
    own_node: Option<&str>,
) -> Result<proto::DeviceInfo> {
    let mut devices = open(ctx, root)?;
    let target = devices.resolve(selector).map_err(registry)?;
    if own_node.is_some() && target.node_id.as_deref() == own_node {
        return Err(Error::Config(format!(
            "{} is this device; retire it from another device",
            target.name
        )));
    }
    let device = devices.retire(selector).map_err(registry)?;
    Ok(info(&device, own_node))
}

/// Bring the retired device `selector` names back.
pub fn restore(
    ctx: &AppContext,
    root: &Path,
    selector: &str,
    own_node: Option<&str>,
) -> Result<proto::DeviceInfo> {
    let device = open(ctx, root)?.restore(selector).map_err(registry)?;
    Ok(info(&device, own_node))
}

/// Change the record `selector` names.
pub fn set(
    ctx: &AppContext,
    root: &Path,
    params: &proto::DeviceSetParams,
    own_node: Option<&str>,
) -> Result<proto::DeviceInfo> {
    let mut devices = open(ctx, root)?;
    let mut device = devices.resolve(&params.selector).map_err(registry)?.clone();
    if let Some(priority) = params.priority {
        device = devices
            .set_priority(&params.selector, priority)
            .map_err(registry)?;
    }
    Ok(info(&device, own_node))
}

/// Add `device.*` to `router`. `current` must have a sync runtime.
pub fn device_router(current: Arc<Current>, router: Router) -> Router {
    fn root(current: &Current) -> std::result::Result<std::path::PathBuf, RpcError> {
        current.root().ok_or_else(|| rpc_error(&Error::NoWorkspace))
    }
    fn own(current: &Current) -> Option<String> {
        current.sync().map(|runtime| runtime.node().node_id())
    }
    fn encode<T: serde::Serialize>(value: T) -> std::result::Result<serde_json::Value, RpcError> {
        serde_json::to_value(value).map_err(|e| RpcError::internal(e.to_string()))
    }
    fn params<T: serde::de::DeserializeOwned>(
        value: serde_json::Value,
    ) -> std::result::Result<T, RpcError> {
        serde_json::from_value(value)
            .map_err(|e| RpcError::invalid_params(format!("bad parameters: {e}")))
    }

    let (listing, inviting, retiring, restoring, setting) = (
        Arc::clone(&current),
        Arc::clone(&current),
        Arc::clone(&current),
        Arc::clone(&current),
        current,
    );
    router
        .method(proto::DEVICE_LIST, move |_| {
            let current = Arc::clone(&listing);
            async move {
                let devices = list(current.ctx(), &root(&current)?, own(&current).as_deref())
                    .map_err(|e| rpc_error(&e))?;
                encode(proto::DeviceListResult { devices })
            }
        })
        .method(proto::DEVICE_INVITE, move |ctx| {
            let current = Arc::clone(&inviting);
            async move {
                let p: proto::DeviceInviteParams = params(ctx.params)?;
                let status = current.status().await;
                let (Some(runtime), Some(workspace_id)) = (current.sync(), status.workspace_id)
                else {
                    return Err(rpc_error(&Error::NotSynced));
                };
                let ttl = p.ttl_secs.map_or(DEFAULT_INVITE_TTL, Duration::from_secs);
                let ticket = runtime
                    .node()
                    .invite(workspace_id, &p.name, ttl)
                    .map_err(|e| rpc_error(&e))?;
                encode(proto::DeviceInviteResult { ticket })
            }
        })
        .method(proto::DEVICE_RETIRE, move |ctx| {
            let current = Arc::clone(&retiring);
            async move {
                let p: proto::DeviceSelector = params(ctx.params)?;
                encode(
                    retire(
                        current.ctx(),
                        &root(&current)?,
                        &p.selector,
                        own(&current).as_deref(),
                    )
                    .map_err(|e| rpc_error(&e))?,
                )
            }
        })
        .method(proto::DEVICE_RESTORE, move |ctx| {
            let current = Arc::clone(&restoring);
            async move {
                let p: proto::DeviceSelector = params(ctx.params)?;
                encode(
                    restore(
                        current.ctx(),
                        &root(&current)?,
                        &p.selector,
                        own(&current).as_deref(),
                    )
                    .map_err(|e| rpc_error(&e))?,
                )
            }
        })
        .method(proto::DEVICE_SET, move |ctx| {
            let current = Arc::clone(&setting);
            async move {
                let p: proto::DeviceSetParams = params(ctx.params)?;
                encode(
                    set(
                        current.ctx(),
                        &root(&current)?,
                        &p,
                        own(&current).as_deref(),
                    )
                    .map_err(|e| rpc_error(&e))?,
                )
            }
        })
}
