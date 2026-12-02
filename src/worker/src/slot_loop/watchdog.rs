//! The watchdog around one decoder call (09 section 3, step 4, tier 2) and the lease abort.
//!
//! A call that goes silent for `decoder_silence_timeout`, or whose lease is lost, or that has not answered
//! `decoder_cancel_grace` after its wall limit, is cancelled; the decoder then gets `decoder_cancel_grace`
//! to answer before the call is dropped, which closes the connection. Tier 1, the runner's own stall kill,
//! answers `Stalled` inside the decoder and is not seen here.
//!
//! The wall limit sent with the request bounds the whole request inside the decoder (10 section 2), which
//! answers `LimitExceeded{wall}` once it is spent: that answer is the normal end of a call out of time, and
//! it is permanent. The margin of `decoder_cancel_grace` over the sent wall lets that answer, which comes after
//! the decoder's own kill and clean-up, arrive before the wall trip here; the trip is the backstop for a
//! decoder that does not answer at all. Such a decoder holds the slot at most the wall plus twice the grace.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use media_shared::decoder_protocol::Event;
use sc_observability::log_warn;
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until, timeout};

use super::config::{KindConfig, LoopConfig};
use super::failure::Stop;
use super::lease::{Lease, LeaseEnd};
use crate::decoder_client::{CallError, Unhealthy};

/// Stands in for a limit too large for the clock. Loaded settings never reach it (`sc_config` bounds the timers in every
/// environment); a `LoopConfig` built by hand, a public type, can.
const FAR: Duration = Duration::from_secs(365 * 24 * 3600);

/// `from + after`, which `Instant`'s `+` panics on when it overflows.
fn deadline(from: Instant, after: Duration) -> Instant {
    from.checked_add(after).unwrap_or_else(|| from + FAR)
}

/// The limits of one job's decoder calls.
#[derive(Debug, Clone, Copy)]
pub(super) struct Watchdog {
    silence: Duration,
    grace: Duration,
    /// The sent wall limit plus `decoder_cancel_grace`: when the wall trip cuts a call that has not answered.
    wall_trip: Duration,
}

/// The two signals a decoder call shares with its watcher: every event the decoder sends, and the request to
/// cancel the call.
pub(super) struct Tap {
    events: Arc<Notify>,
    cancel: Arc<Notify>,
}

enum Trip {
    Silent,
    WallLimit,
    Lease(LeaseEnd),
}

impl Tap {
    pub(super) fn new() -> Self {
        Self {
            events: Arc::new(Notify::new()),
            cancel: Arc::new(Notify::new()),
        }
    }

    /// The event sink of the call: any event proves the decoder is alive.
    pub(super) fn sink(&self) -> impl FnMut(Event) + Send + use<> {
        let events = Arc::clone(&self.events);
        move |_| events.notify_one()
    }

    /// The cancel future of the call; it completes once the watcher asks for a cancel.
    pub(super) fn cancel(&self) -> impl Future<Output = ()> + Send + use<> {
        let cancel = Arc::clone(&self.cancel);
        async move { cancel.notified().await }
    }
}

impl Watchdog {
    pub(super) fn new(config: &LoopConfig, kind: &KindConfig) -> Self {
        Self {
            silence: config.silence_timeout,
            grace: config.cancel_grace,
            wall_trip: kind.wall().saturating_add(config.cancel_grace),
        }
    }

    /// Drives `call`, which must have been built with `tap`'s sink and cancel, to its answer. A typed answer
    /// of the decoder, including `Cancelled`, comes back as `Ok`; the cases that end the job early come back
    /// as the `Stop` that closes it. A slot-level stop (`Stop::Unhealthy`) leaves the connection for the
    /// caller to close.
    pub(super) async fn watch<T>(
        &self,
        lease: &mut Lease,
        tap: &Tap,
        call: impl Future<Output = Result<T, CallError>>,
    ) -> Result<Result<T, CallError>, Stop> {
        let mut call = std::pin::pin!(call);
        let started = Instant::now();
        let wall_at = deadline(started, self.wall_trip);
        let mut silence_at = deadline(started, self.silence);
        let trip = loop {
            tokio::select! {
                biased;
                answer = &mut call => return Ok(answer),
                () = tap.events.notified() => silence_at = deadline(Instant::now(), self.silence),
                () = sleep_until(silence_at) => break Trip::Silent,
                () = sleep_until(wall_at) => break Trip::WallLimit,
                end = lease.ended() => break Trip::Lease(end),
            }
        };
        tap.cancel.notify_one();
        if timeout(self.grace, call.as_mut()).await.is_err() {
            log_warn!("decoder did not answer the cancel in time");
        }
        Err(match trip {
            Trip::Silent => Stop::Unhealthy(Unhealthy::Silent),
            Trip::WallLimit => Stop::Unhealthy(Unhealthy::WallLimit),
            Trip::Lease(end) => Stop::from(end),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duration_the_clock_cannot_hold_still_gets_a_later_deadline() {
        // Arrange
        let from = Instant::now();

        // Act
        let at = deadline(from, Duration::MAX);

        // Assert
        assert!(at >= from + Duration::from_secs(24 * 3600));
    }

    #[test]
    fn a_short_duration_is_added_as_given() {
        // Arrange
        let from = Instant::now();

        // Act
        let at = deadline(from, Duration::from_millis(400));

        // Assert
        assert_eq!(at, from + Duration::from_millis(400));
    }
}
