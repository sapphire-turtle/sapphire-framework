//! The `pair/1` protocol, answered for this bridge's workgroup.
//!
//! The protocol is [`sapphire_framework_net::pairing`]'s; this module admits joiners into
//! the workgroup's ledger.

pub use sapphire_framework_net::pairing::*;

use sapphire_registry::Device;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::error::Result;
use crate::invite::Invites;
use crate::workgroup::Workgroup;

/// Answer one join request for `workgroup`, and get the device this host just admitted
/// plus its own. See [`sapphire_framework_net::pairing::admit`] for the order of things.
pub async fn admit<S>(
    stream: S,
    invites: &mut Invites,
    workgroup: &Workgroup,
    inviter: &Device,
) -> Result<Option<(Device, Device)>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let group = Group {
        id: workgroup.id,
        name: &workgroup.name,
        devices: workgroup.devices()?,
    };
    Ok(sapphire_framework_net::pairing::admit(stream, invites, group, inviter).await?)
}
