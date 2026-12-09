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
    params: &proto::DeviceSetParams,
    own_node: Option<&str>,
) -> Result<proto::DeviceInfo> {
    let mut devices = open(ctx, root)?;
    let target = devices.resolve(&params.selector).map_err(registry)?;
    if own_node.is_some() && target.node_id.as_deref() == own_node {
        return Err(Error::Config(format!(
            "{} is this device; retire it from another device",
            target.name
        )));
    }
    let device = devices.retire(&params.selector).map_err(registry)?;
    Ok(info(&device, own_node))
}

/// Bring the retired device `selector` names back.
pub fn restore(
    ctx: &AppContext,
    root: &Path,
    params: &proto::DeviceSetParams,
    own_node: Option<&str>,
) -> Result<proto::DeviceInfo> {
    let device = open(ctx, root)?
        .restore(&params.selector)
        .map_err(registry)?;
    Ok(info(&device, own_node))
}

/// Change the record `selector` names: name, priority, or both. A rename keeps the id and
/// the node id; the new name is what every device resolves it by from then on.
pub fn set(
    ctx: &AppContext,
    root: &Path,
    params: &proto::DeviceSetParams,
    own_node: Option<&str>,
) -> Result<proto::DeviceInfo> {
    let mut devices = open(ctx, root)?;
    let mut device = devices.resolve(&params.selector).map_err(registry)?.clone();
    if let Some(name) = params.name.as_deref() {
        device = devices.rename(&params.selector, name).map_err(registry)?;
    }
    if let Some(priority) = params.priority {
        device = devices
            .set_priority(&device.name, priority)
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
                let p: proto::DeviceSetParams = params(ctx.params)?;
                encode(
                    retire(
                        current.ctx(),
                        &root(&current)?,
                        &p,
                        own(&current).as_deref(),
                    )
                    .map_err(|e| rpc_error(&e))?,
                )
            }
        })
        .method(proto::DEVICE_RESTORE, move |ctx| {
            let current = Arc::clone(&restoring);
            async move {
                let p: proto::DeviceSetParams = params(ctx.params)?;
                encode(
                    restore(
                        current.ctx(),
                        &root(&current)?,
                        &p,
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

/// What [`import_workgroup`] did.
#[derive(Debug)]
pub struct WorkgroupImport {
    /// The workgroup the records came from.
    pub workgroup: grain_id::GrainId,
    /// How many records were copied, this device's included.
    pub imported: usize,
    /// This device's record, now carrying this app's node id.
    pub own: Device,
    /// Whether the bridge's routing table held rows for this app, now removed.
    pub unrouted: bool,
}

/// The bridge's data directory: `SAPPHIRE_BRIDGE_DIR`, or `<data dir>/sapphire-bridge`.
pub fn default_bridge_dir() -> Option<std::path::PathBuf> {
    match std::env::var_os("SAPPHIRE_BRIDGE_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => Some(dir.into()),
        None => sapphire_workspace::dirs::data_dir().map(|d| d.join(sapphire_ipc::BRIDGE_DIR_NAME)),
    }
}

/// The one-time migration off the bridge (#442, spec §7): copy the bridge workgroup's device
/// ledger into the workspace at `root`.
///
/// Ids, names, priorities and retirements carry over, so content that names a device by its
/// id still resolves. Every node id is cleared, since no other device's app has an endpoint
/// yet: each re-pairs with `workspace join <ticket> --as <name>`, which claims its record.
/// This device's record, found by the bridge's node id, gets `own_node`, this app's.
///
/// `workgroup` picks the workgroup when the bridge belongs to several. The workspace's ledger
/// may hold this device's own record (enabling sync writes one) and nothing else. The app's
/// rows go from the bridge's routing table, so the bridge stops answering for it.
pub fn import_workgroup(
    ctx: &AppContext,
    root: &Path,
    bridge_dir: &Path,
    workgroup: Option<grain_id::GrainId>,
    bridge_node: &str,
    own_node: &str,
) -> Result<WorkgroupImport> {
    let workgroup = match workgroup {
        Some(id) => id,
        None => only_workgroup(bridge_dir)?,
    };
    let source_dir = bridge_dir
        .join("workgroups")
        .join(workgroup.to_string())
        .join("root")
        .join("devices");
    if !source_dir.is_dir() {
        return Err(Error::Config(format!(
            "{}: no such workgroup ledger",
            source_dir.display()
        )));
    }
    let source = Devices::open(&source_dir).map_err(registry)?;
    let Some(own_id) = source.by_node_id(bridge_node).map(|d| d.id) else {
        return Err(Error::Config(format!(
            "this host's bridge ({bridge_node}) is not in workgroup {workgroup}'s ledger"
        )));
    };

    let target_dir = devices_dir(ctx, root);
    let existing = Devices::open(&target_dir).map_err(registry)?;
    if let Some(other) = existing
        .entries()
        .iter()
        .find(|d| d.node_id.as_deref() != Some(own_node))
    {
        return Err(Error::Config(format!(
            "{} already holds other devices ({}); import into a workspace no other device has joined",
            target_dir.display(),
            other.name
        )));
    }
    // This device's record from enabling sync gives way to its workgroup record.
    for device in existing.entries() {
        if device.id != own_id {
            std::fs::remove_file(target_dir.join(device.file_name()))?;
        }
    }

    let mut own = None;
    for device in source.entries() {
        let mut device = device.clone();
        device.node_id = (device.id == own_id).then(|| own_node.to_owned());
        Devices::write_record(&target_dir, &device).map_err(registry)?;
        if device.id == own_id {
            own = Some(device);
        }
    }
    let unrouted = unroute(&bridge_dir.join("routes.toml"), ctx.app_name)?;
    Ok(WorkgroupImport {
        workgroup,
        imported: source.entries().len(),
        own: own.expect("the own record is among the source's"),
        unrouted,
    })
}

/// The only workgroup under `bridge_dir`, or an error naming the choices.
fn only_workgroup(bridge_dir: &Path) -> Result<grain_id::GrainId> {
    let dir = bridge_dir.join("workgroups");
    let mut ids: Vec<grain_id::GrainId> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    ids.sort();
    match ids.as_slice() {
        [] => Err(Error::Config(format!("{}: no workgroups", dir.display()))),
        [id] => Ok(*id),
        _ => Err(Error::Config(format!(
            "the bridge belongs to several workgroups; pick one with --workgroup: {}",
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// Drop `app`'s rows from the bridge's routing table at `path`. Whether there were any.
fn unroute(path: &Path, app: &str) -> Result<bool> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| Error::Config(format!("{}: {e}", path.display())))?;
    let Some(routes) = doc
        .get_mut("route")
        .and_then(|item| item.as_array_of_tables_mut())
    else {
        return Ok(false);
    };
    let before = routes.len();
    routes.retain(|row| row.get("app_name").and_then(|v| v.as_str()) != Some(app));
    if routes.len() == before {
        return Ok(false);
    }
    // The file's header comment is the first row's decoration, so it can leave with that row.
    let header_len = text
        .lines()
        .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
        .map(|l| l.len() + 1)
        .sum::<usize>()
        .min(text.len());
    let header = &text[..header_len];
    let mut out = doc.to_string();
    if !out.starts_with(header) {
        out = format!("{header}{}", out.trim_start());
    }
    std::fs::write(path, out)?;
    Ok(true)
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use sapphire_registry::Devices;

    static CTX: AppContext = AppContext::new("import-test");

    fn record(dir: &Path, name: &str, node: Option<&str>, retired: bool) -> Device {
        let mut devices = Devices::open(dir).unwrap();
        let device = devices.add(name, node.map(str::to_owned), None).unwrap();
        if retired {
            devices.retire(name).unwrap()
        } else {
            device
        }
    }

    struct Setup {
        _tmp: tempfile::TempDir,
        root: std::path::PathBuf,
        bridge: std::path::PathBuf,
        workgroup: grain_id::GrainId,
    }

    fn setup() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("notes");
        std::fs::create_dir_all(root.join(".import-test")).unwrap();
        let bridge = tmp.path().join("bridge");
        let workgroup = grain_id::GrainId::random();
        let ledger = bridge
            .join("workgroups")
            .join(workgroup.to_string())
            .join("root")
            .join("devices");
        record(&ledger, "desk", Some("bridge-desk"), false);
        record(&ledger, "phone", Some("bridge-phone"), false);
        record(&ledger, "old-laptop", Some("bridge-old"), true);
        std::fs::write(
            bridge.join("routes.toml"),
            "# header\n\n[[route]]\nworkspace_id = \"aaaaaaa\"\napp_name = \"import-test\"\n\n[[route]]\nworkspace_id = \"bbbbbbb\"\napp_name = \"other\"\n",
        )
        .unwrap();
        Setup {
            _tmp: tmp,
            root,
            bridge,
            workgroup,
        }
    }

    #[test]
    fn the_records_come_over_with_only_this_devices_node_id() {
        let s = setup();
        // Enabling sync wrote this device a record of its own; the import replaces it.
        record(&devices_dir(&CTX, &s.root), "desk", Some("app-desk"), false);

        let done =
            import_workgroup(&CTX, &s.root, &s.bridge, None, "bridge-desk", "app-desk").unwrap();

        assert_eq!(done.workgroup, s.workgroup);
        assert_eq!(done.imported, 3);
        assert!(done.unrouted);
        let source = Devices::open(
            &s.bridge
                .join("workgroups")
                .join(s.workgroup.to_string())
                .join("root/devices"),
        )
        .unwrap();
        let imported = Devices::open(&devices_dir(&CTX, &s.root)).unwrap();
        assert_eq!(imported.entries().len(), 3);
        for device in source.entries() {
            let copy = imported.get(device.id).expect("the same id");
            assert_eq!(copy.name, device.name);
            assert_eq!(copy.retired_at, device.retired_at);
            let expected = (device.name == "desk").then_some("app-desk");
            assert_eq!(copy.node_id.as_deref(), expected, "{}", device.name);
        }
        assert_eq!(done.own.name, "desk");
        let routes = std::fs::read_to_string(s.bridge.join("routes.toml")).unwrap();
        assert!(!routes.contains("import-test"), "{routes}");
        assert!(routes.contains("app_name = \"other\""), "{routes}");
        assert!(routes.starts_with("# header"), "{routes}");
    }

    #[test]
    fn a_ledger_with_other_devices_is_not_overwritten() {
        let s = setup();
        record(&devices_dir(&CTX, &s.root), "desk", Some("app-desk"), false);
        record(
            &devices_dir(&CTX, &s.root),
            "tablet",
            Some("app-tablet"),
            false,
        );
        let err = import_workgroup(&CTX, &s.root, &s.bridge, None, "bridge-desk", "app-desk")
            .unwrap_err();
        assert!(err.to_string().contains("tablet"), "{err}");
    }

    #[test]
    fn a_host_missing_from_the_ledger_is_refused() {
        let s = setup();
        let err =
            import_workgroup(&CTX, &s.root, &s.bridge, None, "elsewhere", "app-desk").unwrap_err();
        assert!(err.to_string().contains("not in workgroup"), "{err}");
    }

    #[test]
    fn several_workgroups_need_one_named() {
        let s = setup();
        let second = grain_id::GrainId::random();
        let ledger = s
            .bridge
            .join("workgroups")
            .join(second.to_string())
            .join("root/devices");
        record(&ledger, "desk", Some("bridge-desk"), false);
        let err = import_workgroup(&CTX, &s.root, &s.bridge, None, "bridge-desk", "app-desk")
            .unwrap_err();
        assert!(err.to_string().contains("--workgroup"), "{err}");
        let done = import_workgroup(
            &CTX,
            &s.root,
            &s.bridge,
            Some(second),
            "bridge-desk",
            "app-desk",
        )
        .unwrap();
        assert_eq!(done.imported, 1);
    }
}
