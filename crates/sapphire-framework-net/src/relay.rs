//! Relay configuration, merged from this device's `[net]` and the one its peers announce.
//!
//! Two sources decide which relays a device uses, and neither overrides the other. The
//! device's `[net]` is local preference; the announced one is what a self-hosted relay's
//! owner publishes to every member, synced with the rest of the shared state. They are
//! **merged**: a device keeps its own relays and gains the announced ones, because a device
//! that lost its own relay by joining would be worse off than before. The public relays go
//! off only when both sides turn them off, so one side cannot silently strand the other.

use crate::error::{Error, Result};
use crate::net::NetConfig;

/// The relays this host's endpoint should use.
///
/// The endpoint reads this through [`relay_mode`](crate::iroh::relay_mode) — which lives
/// behind the `iroh` feature — so this type stays free of iroh and a build without the
/// transport can still compute and validate its configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayConfig {
    /// The custom relay URLs, deduplicated: the device's own first, then the announced ones.
    pub urls: Vec<String>,
    /// Whether the public relays stay on in addition to `urls`.
    pub use_default: bool,
}

/// Merge this device's relay configuration with the announced one.
///
/// `announced` is `None` for a device that has nothing announced to it (no shared state yet,
/// or nothing published there): it simply uses its own configuration — the defaults keep
/// the public relays on.
///
/// Every URL on either side is validated here rather than where the endpoint is built, so a
/// typo in either file is a configuration error at startup, not a silent lack of
/// connectivity after it.
pub fn merge_relays(host: &NetConfig, announced: Option<&NetConfig>) -> Result<RelayConfig> {
    let default = NetConfig::default();
    let announced = announced.unwrap_or(&default);
    for url in host.relays.iter().chain(&announced.relays) {
        if let Err(err) = url::Url::parse(url) {
            return Err(Error::Config(format!("{url}: not a relay URL: {err}")));
        }
    }
    let mut urls: Vec<String> = Vec::with_capacity(host.relays.len() + announced.relays.len());
    for url in host.relays.iter().chain(&announced.relays) {
        if !urls.contains(url) {
            urls.push(url.clone());
        }
    }
    Ok(RelayConfig {
        urls,
        // One side alone must not be able to strand the other: the public relays go off
        // only when both sides turned them off.
        use_default: host.use_default_relays || announced.use_default_relays,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host_with(urls: &[&str], use_default: bool) -> NetConfig {
        NetConfig {
            relays: urls.iter().map(|u| (*u).to_owned()).collect(),
            use_default_relays: use_default,
            ..NetConfig::default()
        }
    }

    #[test]
    fn with_no_configuration_the_public_relays_are_used() {
        let config = merge_relays(&NetConfig::default(), None).unwrap();
        assert!(config.use_default);
        assert!(config.urls.is_empty());
    }

    #[test]
    fn a_hosts_own_relay_is_used() {
        let config = merge_relays(&host_with(&["https://relay.example"], true), None).unwrap();
        assert_eq!(config.urls, vec!["https://relay.example".to_owned()]);
        assert!(config.use_default);
    }

    #[test]
    fn the_two_sources_are_merged_not_overridden() {
        let announced = host_with(&["https://group.example"], true);
        let config = merge_relays(
            &host_with(&["https://mine.example"], true),
            Some(&announced),
        )
        .unwrap();

        let mut urls = config.urls.clone();
        urls.sort();
        assert_eq!(
            urls,
            vec![
                "https://group.example".to_owned(),
                "https://mine.example".to_owned()
            ],
            "a device must not lose its own relay by joining"
        );
    }

    #[test]
    fn a_duplicate_relay_appears_once() {
        let announced = host_with(&["https://same.example"], true);
        let config = merge_relays(
            &host_with(&["https://same.example"], true),
            Some(&announced),
        )
        .unwrap();
        assert_eq!(config.urls.len(), 1);
    }

    #[test]
    fn the_public_relays_go_off_only_when_both_sides_say_so() {
        let announced = host_with(&[], false);
        // Host still wants them.
        assert!(
            merge_relays(&host_with(&[], true), Some(&announced))
                .unwrap()
                .use_default
        );
        // Both say no.
        assert!(
            !merge_relays(&host_with(&[], false), Some(&announced))
                .unwrap()
                .use_default
        );
    }

    #[test]
    fn a_relay_url_that_is_not_a_url_is_refused() {
        let err = merge_relays(&host_with(&["not a url"], true), None).unwrap_err();
        assert!(err.to_string().contains("not a url"), "{err}");
    }

    #[test]
    fn a_bad_announced_url_is_refused_too() {
        let announced = host_with(&["not a url either"], true);
        let err = merge_relays(&host_with(&[], true), Some(&announced)).unwrap_err();
        assert!(err.to_string().contains("not a relay URL"), "{err}");
        assert!(err.to_string().contains("not a url either"), "{err}");
    }

    #[test]
    fn a_good_url_on_both_sides_is_accepted() {
        let announced = host_with(&["https://group.example"], true);
        let config = merge_relays(
            &host_with(&["https://group.example"], true),
            Some(&announced),
        )
        .unwrap();
        assert_eq!(config.urls, vec!["https://group.example".to_owned()]);
        assert!(config.use_default);
    }
}
