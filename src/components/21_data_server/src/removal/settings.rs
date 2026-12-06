//! The removal keeper's settings (D12): constructor values with defaults until AZ-4521 types them in the
//! configuration. A delay below [`DELAY_FLOOR`] is refused: a data server keeps removed files at least as long as the
//! main server does (AC-9, AC-30).

use std::time::Duration;

use thiserror::Error;

const DAY: Duration = Duration::from_secs(86_400);

/// The shortest removal delay a data server accepts: the main server's own retention (AC-30).
pub const DELAY_FLOOR: Duration = Duration::from_secs(7 * 86_400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovalSettings {
    /// How long a copy stays after this data server first saw its file gone, on its own clock.
    pub delay: Duration,
    /// Distinct user files seen gone within `window` that stop every removal (previews and transcodes not counted).
    pub threshold: u64,
    pub window: Duration,
    /// Removals wait while the main server's clock differs from this one by more than this.
    pub clock_limit: Duration,
    /// Held copies one step looks up; the next step continues from there, so a pass spans several steps.
    pub scan_budget: u32,
    /// Held ids asked of 04 and looked up in the replica at once.
    pub page_size: u32,
}

impl Default for RemovalSettings {
    fn default() -> Self {
        RemovalSettings {
            delay: 30 * DAY,
            threshold: 200,
            window: DAY,
            clock_limit: Duration::from_secs(3600),
            scan_budget: 10_000,
            page_size: 500,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RemovalSettingsError {
    /// The delay is shorter than the main server keeps removed files.
    #[error(
        "removal delay below the floor of {} days: a data server keeps removed files at least as long as the main server",
        floor.as_secs() / 86_400
    )]
    DelayBelowFloor { floor: Duration },
}

impl RemovalSettings {
    /// The settings when the delay is at least [`DELAY_FLOOR`], with a threshold, a scan budget and a page of at
    /// least one.
    pub fn checked(self) -> Result<Self, RemovalSettingsError> {
        if self.delay < DELAY_FLOOR {
            return Err(RemovalSettingsError::DelayBelowFloor { floor: DELAY_FLOOR });
        }
        Ok(RemovalSettings {
            threshold: self.threshold.max(1),
            scan_budget: self.scan_budget.max(1),
            page_size: self.page_size.max(1),
            ..self
        })
    }
}
