//! A data server's own status (AZ-4520): the figures it reports, the alarms in force with the time each started, and
//! the check-in message of D14. Evaluated from what the run loop's steps last found ([`StatusInputs`]); each alarm
//! clears when its condition ends. The start times live in memory: after a restart an alarm still in force starts
//! again at the first evaluation. Ids and counts only, never a file name.

mod board;
mod board_repo;
mod check_in;
mod main_check_in;
mod sender;

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use contracts::{ActiveAlarm, AlarmCode, CopyStatusItem, VolumeUsage};
use sc_clock::Timestamp;
use uuid::Uuid;

pub use board::{DataServerHealth, MainStatusBoard};
pub use check_in::CheckInMessage;
pub use main_check_in::MainCheckIn;
pub use sender::{CheckIn, CheckInSetupError};

use crate::copy::CopyTally;
use crate::removal::MassDeleteStop;
use crate::standby::LagState;

/// Thresholds of the alarms that count time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusSettings {
    /// A missing file older than this (by the main server's record of it) raises `CopyBehind`, counting every
    /// missing file then.
    pub copy_behind: Duration,
    /// No contact with the main server for longer than this raises `NoContact`.
    pub contact_limit: Duration,
}

impl Default for StatusSettings {
    fn default() -> Self {
        StatusSettings {
            copy_behind: Duration::from_secs(24 * 60 * 60),
            contact_limit: Duration::from_secs(10 * 60),
        }
    }
}

/// What the run loop's steps last found; `None` for what could not be read.
#[derive(Debug, Clone, Default)]
pub struct StatusInputs {
    pub tally: Option<CopyTally>,
    pub lag: Option<LagState>,
    pub space: Option<VolumeUsage>,
    pub space_limit: Option<u64>,
    /// The last copy step stopped at the space limit or the free-space floor.
    pub space_full: bool,
    pub freeze: Option<MassDeleteStop>,
    /// Damaged copies the last finished self-check pass could not repair.
    pub unrepaired: Option<u64>,
    pub dated_copy_failed: bool,
    pub key_bundle_rejected: bool,
    pub clock_skew: bool,
    /// The last time the main server answered this data server.
    pub last_contact: Option<Timestamp>,
    pub release: String,
}

pub struct StatusBook {
    data_server_id: Uuid,
    settings: StatusSettings,
    /// Contact is counted from here until the first one.
    started: Timestamp,
    since: Mutex<BTreeMap<AlarmCode, Timestamp>>,
}

impl StatusBook {
    pub fn new(data_server_id: Uuid, settings: StatusSettings, started: Timestamp) -> Self {
        StatusBook {
            data_server_id,
            settings,
            started,
            since: Mutex::new(BTreeMap::new()),
        }
    }

    /// The status at `now`; alarms whose condition ended are cleared.
    pub fn evaluate(&self, now: Timestamp, inputs: &StatusInputs) -> CopyStatusItem {
        let conditions = self.conditions(now, inputs);
        let mut since = self.since.lock().unwrap_or_else(PoisonError::into_inner);
        since.retain(|code, _| conditions.iter().any(|(active, _, _)| active == code));
        let alarms = conditions
            .into_iter()
            .map(|(code, started, count)| ActiveAlarm {
                code,
                since: started.unwrap_or_else(|| *since.entry(code).or_insert(now)),
                count,
            })
            .collect();
        let tally = inputs.tally;
        CopyStatusItem {
            data_server_id: self.data_server_id,
            files_missing: tally.map(|tally| tally.files_missing),
            bytes_missing: tally.map(|tally| tally.bytes_missing),
            waiting_for_key: tally.map(|tally| tally.waiting_for_key),
            database_lag_seconds: inputs.lag.as_ref().map(|lag| match lag {
                LagState::CaughtUp => 0,
                LagState::Behind { for_how_long, .. } => for_how_long.as_secs(),
            }),
            space_used: inputs.space.map(|space| space.held_bytes),
            space_limit: inputs.space_limit,
            last_contact_at: inputs.last_contact,
            // The missing-file figures were true at the start of the pass that counted them (AC-2).
            as_of: Some(tally.and_then(|tally| tally.as_of).unwrap_or(now)),
            release: Some(inputs.release.clone()),
            alarms,
        }
    }

    /// Each alarm in force with its own start time when it has one, and its count.
    fn conditions(
        &self,
        now: Timestamp,
        inputs: &StatusInputs,
    ) -> Vec<(AlarmCode, Option<Timestamp>, u64)> {
        let mut on = Vec::new();
        if let Some(tally) = inputs.tally
            && let Some(oldest) = tally.oldest_missing
            && age(now, oldest) > self.settings.copy_behind
        {
            on.push((AlarmCode::CopyBehind, None, tally.files_missing));
        }
        if matches!(
            inputs.lag,
            Some(LagState::Behind { alarm: true, .. }) | None
        ) {
            on.push((AlarmCode::DatabaseBehind, None, 1));
        }
        if let Some(stop) = inputs.freeze {
            on.push((
                AlarmCode::MassDeleteFreeze,
                Some(stop.started_at),
                stop.count,
            ));
        }
        if inputs.space_full {
            on.push((AlarmCode::SpaceFull, None, 1));
        }
        if let Some(unrepaired) = inputs.unrepaired.filter(|count| *count > 0) {
            on.push((AlarmCode::DamagedCopy, None, unrepaired));
        }
        if inputs.clock_skew {
            on.push((AlarmCode::ClockSkew, None, 1));
        }
        if inputs.dated_copy_failed {
            on.push((AlarmCode::DatedCopyFailed, None, 1));
        }
        if inputs.key_bundle_rejected {
            on.push((AlarmCode::KeyBundleRejected, None, 1));
        }
        if age(now, inputs.last_contact.unwrap_or(self.started)) > self.settings.contact_limit {
            on.push((AlarmCode::NoContact, None, 1));
        }
        on
    }
}

/// How long ago `at` was; zero when it is ahead of `now`.
fn age(now: Timestamp, at: Timestamp) -> Duration {
    now.checked_duration_since(at).unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests;
