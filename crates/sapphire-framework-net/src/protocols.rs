//! The ALPNs an endpoint speaks, namespaced by the app's protocol prefix.
//!
//! An app's endpoint speaks three protocols — pairing, Hello and workspace sync — each on
//! its own ALPN, all under one prefix the app chooses (spec `2026-11-26-remove-bridge-design`
//! §2): `<prefix>/pair/1`, `<prefix>/hello/1`, `<prefix>/ws/2`. Two apps on one host have
//! two prefixes, so a ticket or an address pasted into the wrong app fails at the TLS
//! handshake rather than reaching a session.
//!
//! The prefix is the app's wire identity: changing it splits the app from every device that
//! still uses the old one.

use crate::error::{Error, Result};

/// The longest ALPN TLS carries (RFC 7301: a one-byte length).
const MAX_ALPN: usize = 255;

/// The longest suffix appended to a prefix: `/hello/1`.
const LONGEST_SUFFIX: &str = "/hello/1";

/// The three ALPNs of one app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protocols {
    prefix: String,
    pair: Vec<u8>,
    hello: Vec<u8>,
    ws: Vec<u8>,
}

impl Protocols {
    /// The ALPNs under `prefix`.
    ///
    /// ALPNs are opaque bytes, so dots and slashes are fine (`example.org/photos`). The
    /// prefix must be non-empty and short enough that every ALPN fits in 255 bytes.
    pub fn new(prefix: &str) -> Result<Protocols> {
        if prefix.is_empty() {
            return Err(Error::Config("the protocol prefix is empty".to_owned()));
        }
        if prefix.len() + LONGEST_SUFFIX.len() > MAX_ALPN {
            return Err(Error::Config(format!(
                "the protocol prefix is {} bytes; at most {} fit in an ALPN",
                prefix.len(),
                MAX_ALPN - LONGEST_SUFFIX.len()
            )));
        }
        Ok(Protocols {
            prefix: prefix.to_owned(),
            pair: format!("{prefix}/pair/1").into_bytes(),
            hello: format!("{prefix}/hello/1").into_bytes(),
            ws: format!("{prefix}/ws/2").into_bytes(),
        })
    }

    /// The prefix the three are built from.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Pairing: unauthenticated, gated by a ticket's secret.
    pub fn pair(&self) -> &[u8] {
        &self.pair
    }

    /// Hello: members only, one stream per (workspace, peer) on a shared connection.
    pub fn hello(&self) -> &[u8] {
        &self.hello
    }

    /// Workspace sync: members only, many streams on a shared connection.
    pub fn ws(&self) -> &[u8] {
        &self.ws
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_alpns_hang_off_the_prefix() {
        let p = Protocols::new("sapphire-journal").unwrap();
        assert_eq!(p.pair(), b"sapphire-journal/pair/1");
        assert_eq!(p.hello(), b"sapphire-journal/hello/1");
        assert_eq!(p.ws(), b"sapphire-journal/ws/2");
        assert_eq!(p.prefix(), "sapphire-journal");
    }

    #[test]
    fn dots_and_slashes_are_fine() {
        let p = Protocols::new("example.org/photos").unwrap();
        assert_eq!(p.ws(), b"example.org/photos/ws/2");
    }

    #[test]
    fn an_empty_prefix_is_refused() {
        assert!(Protocols::new("").is_err());
    }

    #[test]
    fn a_prefix_that_overflows_an_alpn_is_refused() {
        let longest = "a".repeat(MAX_ALPN - LONGEST_SUFFIX.len());
        let p = Protocols::new(&longest).unwrap();
        assert_eq!(p.hello().len(), MAX_ALPN);
        assert!(Protocols::new(&format!("{longest}a")).is_err());
    }
}
