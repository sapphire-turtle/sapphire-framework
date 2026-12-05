//! Running a replica's disk work from async code.
//!
//! A [`Replica`](sapphire_framework_sync::Replica) is synchronous: a scan, an apply or a
//! fetch commits to its redb store, and a commit waits on `fsync`. That wait is normally
//! milliseconds, but a disk that stalls makes it tens of seconds, and a tokio worker that
//! waits that long takes every task queued behind it down too: the server stops answering
//! even calls that never touch the replica.

/// Run `f`, which may block on the disk, without holding up the other tasks of the runtime.
///
/// On a multi-thread runtime this is [`tokio::task::block_in_place`]: the worker hands its
/// queue to another one first. Anywhere else — a current-thread runtime, as some tests use,
/// or no runtime at all — `f` simply runs, as it did before.
pub fn blocking<R>(f: impl FnOnce() -> R) -> R {
    use tokio::runtime::{Handle, RuntimeFlavor};
    match Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(f)
        }
        _ => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// The stall the server met: a task blocked on the disk while another must still be
    /// served. One worker runs both; a call that blocked it directly would stop the ticker
    /// for the whole wait.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_blocked_call_does_not_stall_the_other_tasks() {
        let ticks = tokio::spawn(async {
            let start = Instant::now();
            let mut n = 0;
            while start.elapsed() < Duration::from_millis(400) {
                tokio::time::sleep(Duration::from_millis(10)).await;
                n += 1;
            }
            n
        });
        let blocked = tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            blocking(|| std::thread::sleep(Duration::from_millis(300)));
        });
        blocked.await.unwrap();
        let n = ticks.await.unwrap();
        assert!(
            n > 20,
            "the ticker ran {n} times in 400 ms while a call blocked for 300"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn on_a_current_thread_runtime_it_just_runs() {
        assert_eq!(blocking(|| 7), 7);
    }

    #[test]
    fn without_a_runtime_it_just_runs() {
        assert_eq!(blocking(|| 7), 7);
    }
}
