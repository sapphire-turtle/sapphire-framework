//! Re-exported from [`sapphire_framework_net::iroh`].

pub use sapphire_framework_net::iroh::*;

use std::path::Path;

use crate::error::Result;
use crate::net::NetConfig;
use crate::workgroup::Workgroup;

/// Bind an endpoint, loading or creating the secret key at `key_path`.
///
/// `net` decides what the endpoint offers and uses: `discovery` turns on iroh's address
/// lookup services, and the relay set is the host's own configuration merged with
/// `workgroup`'s published one — see [`relays`](crate::relays) for how the two files
/// combine. A caller that has already merged them (a test, mostly) uses
/// [`IrohTransport::new`] directly.
pub async fn bind_for_workgroup(
    key_path: &Path,
    net: &NetConfig,
    workgroup: Option<&Workgroup>,
) -> Result<IrohTransport> {
    let config = crate::relays(net, workgroup)?;
    Ok(IrohTransport::new(key_path, &crate::protocols(), net, &config).await?)
}
