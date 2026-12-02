//! Host-local network configuration: what this device's endpoint does on the network.

use serde::{Deserialize, Serialize};

/// What this host does on the network.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct NetConfig {
    /// Start a stopped app server when a peer asks for one of its workspaces.
    pub wake_on_sync: bool,
    /// Use discovery services to find peers.
    pub discovery: bool,
    /// Relay URLs to use, in addition to the public ones while `use_default_relays` is on.
    pub relays: Vec<String>,
    /// Keep the public relays on alongside `relays`.
    ///
    /// Off only when this host wants the public relays gone entirely — and, once a
    /// workgroup is joined, not even then on its own: [`merge_relays`](crate::relay::merge_relays) turns
    /// them off only when both sides say so.
    pub use_default_relays: bool,
}

impl Default for NetConfig {
    fn default() -> Self {
        NetConfig {
            wake_on_sync: true,
            discovery: true,
            relays: Vec::new(),
            use_default_relays: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_keep_discovery_and_the_public_relays_on() {
        let net = NetConfig::default();
        assert!(net.wake_on_sync);
        assert!(net.discovery);
        assert!(net.relays.is_empty());
        assert!(net.use_default_relays);
    }

    #[test]
    fn a_table_that_names_one_field_keeps_the_others_default() {
        let net: NetConfig = toml::from_str("wake_on_sync = false\n").unwrap();
        assert!(!net.wake_on_sync);
        assert!(net.discovery);
        assert!(net.use_default_relays);
    }

    #[test]
    fn a_retired_embedded_relay_table_still_parses() {
        // `[net.embedded_relay]` named a relay this build no longer runs (#316); a file
        // that still has one must not stop the network.
        let net: NetConfig =
            toml::from_str("discovery = false\n[embedded_relay]\nbind = \"0.0.0.0:3340\"\n")
                .unwrap();
        assert!(!net.discovery);
    }
}
