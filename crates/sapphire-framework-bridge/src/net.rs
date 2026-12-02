//! Host-local network configuration (`[net]` of the bridge's `config.toml`).
//!
//! The type is [`sapphire_framework_net::net::NetConfig`]; this module reads it from the
//! bridge's configuration file.

use std::path::Path;

pub use sapphire_framework_net::net::NetConfig;

use crate::error::Result;

/// Read `[net]` of the device's `config.toml` at `path`, or the defaults if the file or the
/// table is not there.
///
/// Every field is optional: a `[net]` that sets only `wake_on_sync` leaves discovery on, the
/// relay list empty, and the public relays on. A file that is not TOML, or a `[net]` that
/// does not parse, is an error naming the file, so a typo is reported when the bridge
/// starts; the rest of the file is the embedding loader's to judge.
pub fn load(path: &Path) -> Result<NetConfig> {
    Ok(crate::config_file::read_table(path, crate::config_file::NET)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_the_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let net = load(&tmp.path().join("config.toml")).unwrap();
        assert!(net.wake_on_sync);
        assert!(net.discovery);
        assert!(net.relays.is_empty());
        assert!(net.use_default_relays);
    }

    #[test]
    fn net_config_reads_the_net_table() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "[net]\nwake_on_sync = false\n").unwrap();

        let net = load(&path).unwrap();
        assert!(!net.wake_on_sync);
        assert!(net.discovery);
        assert!(net.relays.is_empty());
        assert!(net.use_default_relays);
    }

    #[test]
    fn the_embed_table_beside_it_does_not_matter() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(
            &path,
            "[net]\ndiscovery = false\n[embed.local]\nenabled = false\n",
        )
        .unwrap();
        assert!(!load(&path).unwrap().discovery);
    }

    #[test]
    fn relays_round_trip_through_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(
            &path,
            "[net]\nwake_on_sync = false\ndiscovery = false\n\
             relays = [\"https://relay.example/\"]\nuse_default_relays = false\n",
        )
        .unwrap();

        let net = load(&path).unwrap();
        assert_eq!(net.relays, vec!["https://relay.example/".to_owned()]);
        assert!(!net.use_default_relays);
    }

    #[test]
    fn an_unreadable_file_names_itself_in_the_error() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "[net]\nwake_on_sync = \"yes\"\n").unwrap();

        let err = load(&path).unwrap_err();
        assert!(err.to_string().contains("config.toml"), "{err}");
    }
}
