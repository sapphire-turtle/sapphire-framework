//! [`Health`]: the services' state in one word, for the shell's status dot and banner.

use crate::client::{Conn, Snapshot};

/// How the app server is doing, as the shell shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// The first refresh has not finished.
    Connecting,
    /// The app server answers.
    Healthy,
    /// It answers, and it found a newer release.
    UpdateAvailable,
    /// It is missing or failing: the shell shows the status banner.
    Problem,
}

impl Health {
    /// Read `snapshot`.
    pub fn of(snapshot: &Snapshot) -> Health {
        if !snapshot.fetched {
            return Health::Connecting;
        }
        let Conn::Up(server) = &snapshot.server else {
            return Health::Problem;
        };
        match &server.update {
            Some(update) if update.enabled && update.update_available => Health::UpdateAvailable,
            _ => Health::Healthy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::ServerState;
    use sapphire_backend::protocol::{CurrentWorkspace, SyncStatusResult, UpdateStatus};

    fn server(sync: Option<bool>, update: Option<UpdateStatus>) -> Conn<ServerState> {
        Conn::Up(ServerState::for_tests(
            sync.map(|enabled| CurrentWorkspace {
                root: "/x/notes".into(),
                reachable: true,
                workspace_id: None,
                sync: SyncStatusResult {
                    enabled,
                    ..SyncStatusResult::not_synced()
                },
            }),
            update,
        ))
    }

    fn snapshot(server: Conn<ServerState>) -> Snapshot {
        Snapshot {
            fetched: true,
            server,
        }
    }

    #[test]
    fn nothing_is_known_before_the_first_refresh() {
        assert_eq!(Health::of(&Snapshot::default()), Health::Connecting);
    }

    #[test]
    fn a_missing_app_server_is_a_problem() {
        assert_eq!(Health::of(&snapshot(Conn::Absent)), Health::Problem);
        assert_eq!(
            Health::of(&snapshot(Conn::Error("closed".into()))),
            Health::Problem
        );
    }

    #[test]
    fn a_running_server_is_healthy_synced_or_not() {
        for sync in [None, Some(false), Some(true)] {
            assert_eq!(Health::of(&snapshot(server(sync, None))), Health::Healthy);
        }
    }

    #[test]
    fn a_found_release_is_reported_when_all_is_well() {
        let update = UpdateStatus {
            enabled: true,
            latest: None,
            update_available: true,
            last_error: None,
        };
        assert_eq!(
            Health::of(&snapshot(server(Some(false), Some(update.clone())))),
            Health::UpdateAvailable
        );
    }
}
