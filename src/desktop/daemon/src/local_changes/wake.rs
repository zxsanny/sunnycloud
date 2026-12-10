//! Notices that the computer slept, because nothing that changed meanwhile was watched.

use std::sync::Arc;
use std::time::Duration;

use sc_clock::{Clock, MonotonicInstant, wake_gap_exceeded};
use tokio::sync::watch;

/// Publishes the moment a wake was noticed, at most half a `gap` after it. One per daemon: it compares two
/// clock readings per tick and touches no disk. Ends with the clock's shutdown or when nobody listens.
pub async fn notice_wakes(
    clock: Arc<dyn Clock>,
    gap: Duration,
    resumed: watch::Sender<Option<MonotonicInstant>>,
) {
    let tick = gap / 2;
    loop {
        let (wall, mono) = (clock.now_utc(), clock.monotonic());
        let Some(next) = mono.checked_add(tick) else {
            return;
        };
        tokio::select! {
            slept = clock.sleep_until_monotonic(next) => if slept.is_err() { return },
            () = resumed.closed() => return,
        }
        let (now_wall, now_mono) = (clock.now_utc(), clock.monotonic());
        // Linux stops the monotonic clock while suspended; Windows lets it run, so there the tick is late.
        let late = now_mono.saturating_duration_since(mono) > tick + gap;
        if late || wake_gap_exceeded(wall, mono, now_wall, now_mono, gap) {
            tracing::info!("the computer was asleep; rescanning all pairs");
            resumed.send_replace(Some(now_mono));
        }
    }
}
