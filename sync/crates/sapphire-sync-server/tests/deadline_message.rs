//! What a missed deadline says.
//!
//! The propagation waits in this suite fail by deadline, and a deadline that names only
//! the condition it waited for tells the reader nothing about the state it waited in
//! (#483). These tests pin the message itself: that a missed wait reports how long and
//! how often it polled, and that the peers variant carries what each host's node saw —
//! including when that report cannot be had at all, which must degrade to a line rather
//! than a second panic.

#![allow(missing_docs)]

#[path = "e2e/common/mod.rs"]
mod common;

use std::time::Duration;

/// The message of the panic `body` raises, as one string.
///
/// `catch_unwind` takes a closure, so the wait is driven to completion inside one: the
/// whole wait unwinds together, and a panic in it cannot be confused with the test's own
/// assertion failures. `AssertUnwindSafe` because the waits capture hosts holding a
/// `SyncRuntime` — nothing in them is state a panic leaves half-written, and what is
/// under test is the message.
async fn panic_message<F, T>(future: F) -> String
where
    F: std::future::Future<Output = T>,
{
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| async {
        future.await
    }));
    // The closure returns a future; drive it so the panic happens inside the guard.
    let outcome = match result {
        Ok(f) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(f)
        })),
        Err(e) => Err(e),
    };
    match outcome {
        Ok(_) => panic!("expected the wait to miss its deadline"),
        Err(e) => e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default(),
    }
}

/// A condition that never holds must report its own progress, not just that it ran out.
#[tokio::test(flavor = "multi_thread")]
async fn a_missed_deadline_reports_how_far_it_got() {
    let message = panic_message(async {
        common::poll_until_with(
            || Option::<()>::None,
            "nothing ever arrives",
            Duration::from_millis(120),
        )
        .await
    })
    .await;
    assert!(
        message.contains("never converged: nothing ever arrives"),
        "the condition must be named: {message}"
    );
    assert!(
        message.contains("gave up after") && message.contains("polls over"),
        "the wait must report its polls and elapsed time: {message}"
    );
    let polls: u64 = message
        .split("gave up after ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert!(
        polls > 1,
        "the deadline must be polled, not checked once: {message}"
    );
}

/// The peers variant must carry the hosts' view of their peers into the message.
#[tokio::test(flavor = "multi_thread")]
async fn a_missed_peers_deadline_reports_what_the_hosts_saw() {
    let net = common::LoopbackNetwork::new();
    let (a, b) = common::synced_pair(&net).await;
    let hosts = vec![a, b];
    let message = panic_message(async move {
        let refs: Vec<&common::Host> = hosts.iter().collect();
        common::poll_until_with_peers(
            || Option::<()>::None,
            "nothing ever arrives",
            Duration::from_millis(120),
            &refs,
        )
    });
    assert!(
        message.contains("never converged: nothing ever arrives"),
        "the condition must be named: {message}"
    );
    assert!(
        message.contains("peers=["),
        "each host's peers must be reported: {message}"
    );
    assert!(
        message.contains("live_sessions=["),
        "each host's live sessions must be reported: {message}"
    );
    assert!(
        message.contains("connected="),
        "the connection state is the question the report exists to answer: {message}"
    );
}

/// A host whose server does not answer must not turn the diagnostic into a hang or a
/// second panic: `sync.peers` is bounded, and its failure is a line in the report.
#[tokio::test(flavor = "multi_thread")]
async fn an_unanswerable_peer_report_degrades_to_a_line() {
    let net = common::LoopbackNetwork::new();
    let a = common::start_host(&net, common::NODE_A, "host-a").await;
    // No app server was started for this host, so its endpoint is absent and the call
    // fails rather than blocking.
    let hosts = vec![a];
    let message = panic_message(async {
        let refs: Vec<&common::Host> = hosts.iter().collect();
        common::poll_until_with_peers(
            || Option::<()>::None,
            "nothing ever arrives",
            Duration::from_millis(120),
            &refs,
        )
        .await
    })
    .await;
    assert!(
        message.contains("never converged: nothing ever arrives"),
        "the original condition must still be the headline: {message}"
    );
    assert!(
        message.contains("sync.peers") || message.contains("host-a"),
        "the failed report must appear as its own line: {message}"
    );
}
