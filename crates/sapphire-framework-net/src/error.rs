//! What can go wrong between two devices.

use thiserror::Error;

/// Errors of the peer layer: transports, pairing, Hello and the files they keep.
#[derive(Debug, Error)]
pub enum Error {
    /// A filesystem operation failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// A device ledger could not be read or written.
    #[error("registry: {0}")]
    Registry(#[from] sapphire_registry::Error),

    /// A file this layer keeps (an invite list, an availability record) is unreadable.
    #[error("{0}")]
    Format(String),

    /// A peer may not connect: it is not a member, or it is retired.
    #[error("{0}")]
    Unauthorized(String),

    /// A configuration value is unreadable or invalid.
    #[error("configuration error: {0}")]
    Config(String),

    /// A peer sent something this side could not make sense of.
    #[error("{0}")]
    Protocol(String),

    /// A peer could not be reached, or a peer stream failed.
    #[error("{0}")]
    Peer(String),
}

/// Convenience alias for peer-layer results.
pub type Result<T> = std::result::Result<T, Error>;
