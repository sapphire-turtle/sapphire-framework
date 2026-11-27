//! Re-exported from [`sapphire_framework_net::peer`].

pub use sapphire_framework_net::peer::*;

#[cfg(test)]
mod tests {
    #[test]
    fn the_data_plane_alpn_matches_the_bridge_apis() {
        // The peer layer carries its own copy so it does not depend on the bridge API; the
        // two must stay the same bytes or bridges of different builds stop talking.
        assert_eq!(super::ALPN, sapphire_bridge_api::ALPN);
    }
}
