//! Recording this bridge's uptime (#190) into `<bridge dir>/availability.toml`.
//!
//! The record and its tiers are [`sapphire_framework_net::availability`]'s; this module runs
//! the tick and hands the tier to the bridge.

use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;

pub use sapphire_framework_net::availability::*;

use crate::{Bridge, Result};

/// Record this bridge's uptime, once a [`TICK`], for as long as it runs, and keep its
/// announced tier current.
pub(crate) async fn run(bridge: Arc<Bridge>) -> Result<()> {
    let path = bridge.dir.availability_toml();
    let mut record = match Record::load(&path) {
        Ok(Some(record)) => record,
        Ok(None) => Record::new(Timestamp::now()),
        Err(err) => {
            // A history that cannot be read starts over: a lower tier for a week is the
            // whole cost.
            tracing::warn!("{err}; starting the availability record over");
            Record::new(Timestamp::now())
        }
    };
    bridge.set_availability(record.tier(Timestamp::now()));

    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    tick.tick().await;
    let mut last = (Instant::now(), Timestamp::now());
    loop {
        tick.tick().await;
        let now = (Instant::now(), Timestamp::now());
        let monotonic = now.0 - last.0;
        let wall = now.1.duration_since(last.1);
        let up = credit(monotonic, wall);
        if Duration::try_from(wall).unwrap_or(Duration::ZERO) > monotonic + TICK {
            tracing::debug!("the host slept for about {}s", wall.as_secs());
        }
        record.add(now.1, up);
        if let Err(err) = record.save(&path) {
            tracing::warn!("could not record availability: {err}");
        }
        bridge.set_availability(record.tier(now.1));
        last = now;
    }
}
