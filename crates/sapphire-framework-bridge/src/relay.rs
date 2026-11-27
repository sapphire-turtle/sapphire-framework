//! Relay configuration: the host's `[net]` merged with the workgroup's published one.
//!
//! The merge itself is [`sapphire_framework_net::relay`]'s; this module only knows where the
//! workgroup keeps its announced `[net]`.

pub use sapphire_framework_net::relay::*;

use crate::error::Result;
use crate::net::NetConfig;
use crate::workgroup::Workgroup;

/// Merge the host's relay configuration with the workgroup's published one.
///
/// A device without a workgroup, or whose workgroup has published nothing yet, simply uses
/// its own configuration. See [`merge_relays`] for the rules.
pub fn relays(host: &NetConfig, workgroup: Option<&Workgroup>) -> Result<RelayConfig> {
    let announced = match workgroup {
        Some(workgroup) => Some(workgroup.published_net()?),
        None => None,
    };
    Ok(merge_relays(host, announced.as_ref())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dir::BridgeDir;

    const NODE_A: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

    fn host_with(urls: &[&str], use_default: bool) -> NetConfig {
        NetConfig {
            relays: urls.iter().map(|u| (*u).to_owned()).collect(),
            use_default_relays: use_default,
            ..NetConfig::default()
        }
    }

    /// A workgroup whose root publishes `net` as `[net]` of `root/config.toml`.
    ///
    /// The returned temporaries must stay alive for the workgroup to stay on disk.
    fn workgroup_with_net(net: &NetConfig) -> (tempfile::TempDir, BridgeDir, Workgroup) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = BridgeDir::at(tmp.path().join("bridge")).unwrap();
        let wg = Workgroup::create(&dir, "home", "laptop", NODE_A).unwrap();
        wg.publish_net(net).unwrap();
        (tmp, dir, wg)
    }

    #[test]
    fn the_workgroups_published_relays_are_merged_in() {
        let (_tmp, _dir, wg) = workgroup_with_net(&host_with(&["https://group.example"], true));
        let config = relays(&host_with(&["https://mine.example"], true), Some(&wg)).unwrap();
        assert_eq!(
            config.urls,
            vec![
                "https://mine.example".to_owned(),
                "https://group.example".to_owned()
            ]
        );
    }

    #[test]
    fn a_workgroup_without_a_published_net_file_contributes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = BridgeDir::at(tmp.path().join("bridge")).unwrap();
        let wg = Workgroup::create(&dir, "home", "laptop", NODE_A).unwrap();
        let config = relays(&host_with(&["https://mine.example"], true), Some(&wg)).unwrap();
        assert_eq!(config.urls, vec!["https://mine.example".to_owned()]);
    }

    #[test]
    fn unknown_embed_keys_in_either_file_do_not_stop_the_network() {
        // What `build_bridge` reads: the device's `[net]`, the workgroup, its `[net]`. An
        // `[embed]` key this build does not know — a newer device's, synced into the root,
        // or a typo in the device file — is the embedding loader's problem, not the
        // network's.
        let (_tmp, dir, wg) = workgroup_with_net(&host_with(&["https://wg.example"], true));
        let mut shared = std::fs::read_to_string(wg.config_toml()).unwrap();
        shared.push_str("[embed.local]\nfuture_key = 1\n");
        std::fs::write(wg.config_toml(), shared).unwrap();
        std::fs::write(
            dir.config_toml(),
            "[net]\nrelays = [\"https://mine.example\"]\n[embed]\nbogus = 1\n",
        )
        .unwrap();

        let host = crate::net::load(&dir.config_toml()).unwrap();
        let wg = Workgroup::open(&dir).unwrap().unwrap();
        let config = relays(&host, Some(&wg)).unwrap();
        assert_eq!(
            config.urls,
            vec![
                "https://mine.example".to_owned(),
                "https://wg.example".to_owned()
            ]
        );
    }

    #[test]
    fn a_bad_url_published_by_the_workgroup_is_refused() {
        let (_tmp, _dir, wg) = workgroup_with_net(&host_with(&["not a url either"], true));

        let err = relays(&host_with(&[], true), Some(&wg)).unwrap_err();
        assert!(err.to_string().contains("not a relay URL"), "{err}");
    }
}
