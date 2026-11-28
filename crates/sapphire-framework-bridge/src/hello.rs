//! The loop that keeps this bridge's Hello links up and its election current.
//!
//! The protocol and the link bookkeeping are [`sapphire_framework_net::hello`]'s; this module
//! knows the workgroup ledger and what this host serves.

use std::sync::Arc;
use std::time::Instant;

use grain_id::GrainId;

pub use sapphire_framework_net::hello::*;

use crate::Bridge;
use crate::election::{Elector, Own};
use crate::peer::BoxedStream;

/// Keep Hello links to every peer, and re-run the election, every interval.
///
/// Only the lower device id of a pair dials, as everywhere else. Never fails: a bridge with
/// no workgroup yet simply has nobody to greet, and asks again next tick.
///
/// Each tick publishes this host's fresh Hello before it dials, so a new link always has
/// something to say at once (see [`exchange`]).
pub(crate) async fn run(bridge: Arc<Bridge>) -> crate::Result<()> {
    let timing = bridge.hello_timing;
    let mut tick = tokio::time::interval(timing.interval);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut elector: Option<Elector> = None;
    loop {
        tick.tick().await;
        let Ok(Some(workgroup)) = bridge.workgroup() else {
            continue;
        };
        let Ok(me) = workgroup.this_device(&bridge.transport().node_id()) else {
            continue;
        };
        let elector = elector.get_or_insert_with(|| Elector::new(me.id, timing.dead));

        let hosting: Vec<GrainId> = bridge
            .route_entries()
            .into_iter()
            .filter(|r| r.app_name != crate::wgsync::WORKSPACE_APP_NAME)
            .filter(|r| bridge.owners().is_online(&r.app_name))
            .map(|r| r.workspace_id)
            .collect();
        let own = Own {
            priority: me.priority,
            availability: bridge.availability(),
            hosting,
        };
        let Ok(devices) = workgroup.devices() else {
            continue;
        };
        // A device retired while its link was up is still heard; end the link, and keep it
        // out of the election even before the link has gone.
        for device in devices.entries().iter().filter(|d| d.is_retired()) {
            bridge.neighbours.cut(device.id);
        }
        let now = Instant::now();
        let heard = electable(
            bridge.neighbours.reachable(now, timing.dead),
            devices.entries(),
        );
        let (hello, roles) = elector.step(now, &own, &heard);
        *bridge.roles.lock().expect("roles") = roles;
        bridge.hello_tx.send_if_modified(|current| {
            let changed = current.as_ref() != Some(&hello);
            *current = Some(hello);
            changed
        });

        // A dialer must not open a link before it has a Hello to send: a silent opener
        // stalls the peer's whole accept loop (see `exchange`).
        if bridge.hello_tx.borrow().is_none() {
            continue;
        }
        for device in devices.entries() {
            if device.id <= me.id || device.is_retired() {
                continue;
            }
            let Some(node_id) = device.node_id.clone() else {
                continue;
            };
            if !bridge.neighbours.begin_link(device.id) {
                continue;
            }
            let link = Arc::clone(&bridge);
            let workgroup_id = workgroup.id;
            let peer = device.id;
            let neighbours = Arc::clone(&bridge.neighbours);
            let task = bridge.spawn_task(async move {
                match link.transport().open_hello(&node_id, workgroup_id).await {
                    Ok(stream) => {
                        exchange(
                            stream,
                            peer,
                            link.hello_tx.subscribe(),
                            Arc::clone(&link.neighbours),
                            link.hello_timing,
                        )
                        .await;
                    }
                    Err(err) => tracing::debug!(%peer, "no hello link: {err}"),
                }
                link.neighbours.end_link(peer);
            });
            neighbours.track(peer, task);
        }
    }
}

/// Answer an inbound Hello stream from an authorized device.
pub(crate) fn serve_inbound(bridge: &Arc<Bridge>, peer: GrainId, stream: BoxedStream) {
    let rx = bridge.hello_tx.subscribe();
    let neighbours = Arc::clone(&bridge.neighbours);
    let timing = bridge.hello_timing;
    let task = bridge.spawn_task(exchange(stream, peer, rx, Arc::clone(&neighbours), timing));
    neighbours.track(peer, task);
}
