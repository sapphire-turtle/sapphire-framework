//! The peer layer of sapphire-framework: how one device reaches another.
//!
//! An endpoint (iroh behind the `iroh` feature, a loopback for tests), the protocols that run
//! on it — pairing (`pair/1`), Hello (`hello/1`) and the workspace stream request — and what
//! the Hellos feed: the primary / secondary election and the availability tier. Nothing
//! here knows who owns the endpoint; that owner keeps the device ledger and runs the loops.
//!
//! Lifted out of `sapphire-framework-bridge` (#442) so that an app server can own an
//! endpoint itself. See `docs/superpowers/specs/2026-11-26-remove-bridge-design.md`.

pub mod availability;
pub mod election;
mod error;
pub mod fs;
pub mod hello;
pub mod invite;
#[cfg(feature = "iroh")]
pub mod iroh;
pub mod net;
pub mod pairing;
pub mod peer;
pub mod protocols;
pub mod relay;

pub use error::{Error, Result};
pub use protocols::Protocols;
