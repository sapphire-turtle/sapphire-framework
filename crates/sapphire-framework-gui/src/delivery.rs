//! [`Delivery`]: whether this device's edits have reached a peer, for the shell's status bar.

use std::path::PathBuf;

use crate::client::{Conn, Snapshot};

/// A `SyncDelivered` the client heard: every edit this device had made to the workspace at
/// `root` reached `device_name` at `at`.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivered {
    /// The workspace the event came from.
    pub root: PathBuf,
    /// The peer that confirmed, as the workspace's ledger names it.
    pub device_name: String,
    /// When the client heard it.
    pub at: jiff::Timestamp,
}

/// Whether this device's edits to the current workspace have left it.
#[derive(Clone, Debug, PartialEq)]
pub enum Delivery {
    /// An edit is pending and a peer that confirms is connected.
    Syncing,
    /// An edit is pending and nothing can take it: no confirming peer, or sync paused.
    Stuck,
    /// Nothing pending; the last delivery for this workspace, if one was heard.
    Synced(Option<Delivered>),
}

impl Delivery {
    /// Read `snapshot`, with `last` the latest delivery heard. `None` when the server is
    /// not up, serves no workspace, or does not sync it.
    pub fn of(snapshot: &Snapshot, last: Option<&Delivered>) -> Option<Delivery> {
        let Conn::Up(server) = &snapshot.server else {
            return None;
        };
        let current = server.current.as_ref()?;
        let sync = &current.sync;
        if !sync.enabled {
            return None;
        }
        Some(if sync.pending_delivery {
            if sync.acknowledging_peers == 0 || sync.paused.is_some() {
                Delivery::Stuck
            } else {
                Delivery::Syncing
            }
        } else {
            // A delivery heard for another workspace — before a switch — says nothing of
            // this one.
            Delivery::Synced(last.filter(|d| d.root == current.root).cloned())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::ServerState;
    use sapphire_backend::protocol::{CurrentWorkspace, SyncStatusResult};

    fn snapshot(current: Option<SyncStatusResult>) -> Snapshot {
        Snapshot {
            fetched: true,
            server: Conn::Up(ServerState::for_tests(
                current.map(|sync| CurrentWorkspace {
                    root: "/ws".into(),
                    reachable: true,
                    workspace_id: None,
                    sync,
                }),
                None,
            )),
        }
    }

    fn sync(pending_delivery: bool, acknowledging_peers: usize) -> SyncStatusResult {
        SyncStatusResult {
            enabled: true,
            pending_delivery,
            acknowledging_peers,
            ..SyncStatusResult::not_synced()
        }
    }

    fn delivered(root: &str) -> Delivered {
        Delivered {
            root: root.into(),
            device_name: "laptop".into(),
            at: jiff::Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn nothing_without_sync() {
        assert_eq!(
            Delivery::of(&snapshot(Some(SyncStatusResult::not_synced())), None),
            None
        );
        assert_eq!(Delivery::of(&snapshot(None), None), None);
        let absent = Snapshot {
            fetched: true,
            ..Snapshot::default()
        };
        assert_eq!(Delivery::of(&absent, None), None);
    }

    #[test]
    fn pending_with_a_peer_is_syncing() {
        assert_eq!(
            Delivery::of(&snapshot(Some(sync(true, 1))), None),
            Some(Delivery::Syncing)
        );
    }

    #[test]
    fn pending_without_a_peer_is_stuck() {
        assert_eq!(
            Delivery::of(&snapshot(Some(sync(true, 0))), None),
            Some(Delivery::Stuck)
        );
    }

    #[test]
    fn paused_and_pending_is_stuck() {
        let paused = SyncStatusResult {
            paused: Some("Offline".into()),
            ..sync(true, 1)
        };
        assert_eq!(
            Delivery::of(&snapshot(Some(paused)), None),
            Some(Delivery::Stuck)
        );
    }

    #[test]
    fn pending_overrides_last_delivery() {
        assert_eq!(
            Delivery::of(&snapshot(Some(sync(true, 1))), Some(&delivered("/ws"))),
            Some(Delivery::Syncing)
        );
    }

    #[test]
    fn synced_carries_the_last_delivery() {
        let last = delivered("/ws");
        assert_eq!(
            Delivery::of(&snapshot(Some(sync(false, 1))), Some(&last)),
            Some(Delivery::Synced(Some(last)))
        );
        assert_eq!(
            Delivery::of(&snapshot(Some(sync(false, 1))), None),
            Some(Delivery::Synced(None))
        );
    }

    #[test]
    fn save_pending_with_a_peer_is_syncing() {
        assert_eq!(
            SaveDelivery::of(&snapshot(Some(sync(true, 1))), Some(ts(10)), None),
            Some(SaveDelivery::Syncing)
        );
    }

    #[test]
    fn save_pending_without_a_peer_is_stuck() {
        assert_eq!(
            SaveDelivery::of(&snapshot(Some(sync(true, 0))), Some(ts(10)), None),
            Some(SaveDelivery::Stuck)
        );
    }

    #[test]
    fn a_delivery_at_or_after_the_save_counts() {
        // The delivery is newer than the save.
        let last = Delivered {
            at: ts(10),
            ..delivered("/ws")
        };
        assert_eq!(
            SaveDelivery::of(&snapshot(Some(sync(false, 1))), Some(ts(5)), Some(&last)),
            Some(SaveDelivery::Synced(Some(last.clone())))
        );
        // Exactly at the save: it counts.
        assert_eq!(
            SaveDelivery::of(&snapshot(Some(sync(false, 1))), Some(ts(10)), Some(&last)),
            Some(SaveDelivery::Synced(Some(last)))
        );
    }

    #[test]
    fn a_delivery_before_the_save_does_not() {
        // The save is newer than the delivery heard, so the ✓ would be stale.
        let last = Delivered {
            at: ts(5),
            ..delivered("/ws")
        };
        assert_eq!(
            SaveDelivery::of(&snapshot(Some(sync(false, 1))), Some(ts(10)), Some(&last)),
            Some(SaveDelivery::Synced(None))
        );
    }

    #[test]
    fn save_without_a_save_yet_shows_the_last_delivery() {
        let last = delivered("/ws");
        assert_eq!(
            SaveDelivery::of(&snapshot(Some(sync(false, 1))), None, Some(&last)),
            Some(SaveDelivery::Synced(Some(last)))
        );
    }

    #[test]
    fn save_of_another_workspace_is_ignored() {
        assert_eq!(
            SaveDelivery::of(
                &snapshot(Some(sync(false, 1))),
                Some(ts(0)),
                Some(&delivered("/old"))
            ),
            Some(SaveDelivery::Synced(None))
        );
    }

    #[test]
    fn save_says_nothing_without_sync() {
        assert_eq!(
            SaveDelivery::of(
                &snapshot(Some(SyncStatusResult::not_synced())),
                Some(ts(0)),
                None
            ),
            None
        );
    }

    fn ts(secs: i64) -> jiff::Timestamp {
        jiff::Timestamp::UNIX_EPOCH
            .checked_add(jiff::Span::new().seconds(secs))
            .unwrap()
    }

    #[test]
    fn delivery_of_another_root_is_ignored() {
        assert_eq!(
            Delivery::of(&snapshot(Some(sync(false, 1))), Some(&delivered("/old"))),
            Some(Delivery::Synced(None))
        );
    }
}

/// What the save indicator beside an app's Save button says, read from the workspace's
/// replication state and the moment this device last saved.
///
/// The status bar's [`Delivery`] answers "have this device's edits left?"; this answers the
/// narrower question an edit screen asks: "did *the save I just made* leave?". The
/// difference is `saved`: a delivery the client heard before the save says nothing about
/// it, so a stale ✓ is not shown for it.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveDelivery {
    /// A save is waiting to be sent, and a peer that confirms is connected.
    Syncing,
    /// A save is waiting and nothing can take it: no confirming peer, or sync paused.
    Stuck,
    /// Nothing waits. `Some` when a delivery for this workspace was heard at or after the
    /// save; `None` when the last one heard was older, or none was.
    Synced(Option<Delivered>),
}

impl SaveDelivery {
    /// Read `snapshot`, with `saved` the moment of this device's last save in this
    /// workspace and `last` the latest delivery heard. `None` when the server is not up,
    /// serves no workspace, or does not sync it — then no indicator is drawn at all.
    pub fn of(
        snapshot: &Snapshot,
        saved: Option<jiff::Timestamp>,
        last: Option<&Delivered>,
    ) -> Option<SaveDelivery> {
        let Conn::Up(server) = &snapshot.server else {
            return None;
        };
        let current = server.current.as_ref()?;
        let sync = &current.sync;
        if !sync.enabled {
            return None;
        }
        if sync.pending_delivery {
            return Some(if sync.acknowledging_peers == 0 || sync.paused.is_some() {
                SaveDelivery::Stuck
            } else {
                SaveDelivery::Syncing
            });
        }
        // Nothing pending. A delivery counts for the save only if it came at or after it,
        // and only for the workspace it was announced for.
        let counts =
            last.filter(|d| d.root == current.root && saved.is_none_or(|saved| d.at >= saved));
        Some(SaveDelivery::Synced(counts.cloned()))
    }
}
