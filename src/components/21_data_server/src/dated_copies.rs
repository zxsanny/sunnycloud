//! Dated database copies (AZ-4519): a daily copy from the data server's own replica, kept for the removal delay
//! plus 7 days (default 37 days), frozen during a mass-delete stop. The copy folder lives on the data server's
//! volume; a copy is a pg_dump compressed file named by its UTC date.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sc_clock::{Clock, Timestamp};
use thiserror::Error;

const DAY: Duration = Duration::from_secs(86_400);

// ── Settings ──────────────────────────────────────────────────────────────────

/// How long dated copies are kept and how often new ones are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatedCopySettings {
    /// Files removed on the main server within this window can still be opened from an older copy.
    pub removal_delay: Duration,
    /// Extra days beyond the removal delay; total retention = `removal_delay + margin`.
    pub margin: Duration,
    /// The interval between successive copies (default: one day).
    pub interval: Duration,
}

impl Default for DatedCopySettings {
    fn default() -> Self {
        DatedCopySettings {
            removal_delay: Duration::from_secs(30 * 86_400),
            margin: 7 * DAY,
            interval: DAY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DatedCopySettingsError {
    #[error(
        "retention ({total_days} days) must be at least the removal delay ({delay_days} days) plus one day"
    )]
    RetentionTooShort { total_days: u64, delay_days: u64 },
}

impl DatedCopySettings {
    pub fn retention(&self) -> Duration {
        self.removal_delay + self.margin
    }

    pub fn checked(self) -> Result<Self, DatedCopySettingsError> {
        let retention = self.retention();
        if retention < self.removal_delay + DAY {
            return Err(DatedCopySettingsError::RetentionTooShort {
                total_days: retention.as_secs() / 86_400,
                delay_days: self.removal_delay.as_secs() / 86_400,
            });
        }
        Ok(self)
    }
}

// ── Copy record ───────────────────────────────────────────────────────────────

/// One dated copy: a file taken at a known time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedCopy {
    pub taken_at: Timestamp,
    pub name: String,
}

// ── Manager ───────────────────────────────────────────────────────────────────

/// Manages the folder of dated copies. Thread-safe; the run loop calls `should_take`, the expiry
/// runs from `expire`, and the alarm is read from `failed`.
pub struct DatedCopyManager {
    clock: Arc<dyn Clock>,
    settings: DatedCopySettings,
    folder: PathBuf,
}

impl DatedCopyManager {
    pub fn new(
        clock: Arc<dyn Clock>,
        settings: DatedCopySettings,
        folder: &Path,
    ) -> Result<Self, DatedCopySettingsError> {
        let settings = settings.checked()?;
        Ok(DatedCopyManager {
            clock,
            settings,
            folder: folder.to_owned(),
        })
    }

    /// Whether a new copy is due: no copies at all, or the latest one is older than the interval.
    pub fn should_take(&self) -> io::Result<bool> {
        let copies = self.list()?;
        if copies.is_empty() {
            return Ok(true);
        }
        let latest = copies.last().unwrap();
        let now = self.clock.now_utc();
        match now.checked_duration_since(latest.taken_at) {
            Some(elapsed) => Ok(elapsed >= self.settings.interval),
            None => Ok(false),
        }
    }

    /// Records that a copy was taken at the given timestamp and returns its file name.
    pub fn record(&self, taken_at: Timestamp) -> String {
        let micros = taken_at.as_unix_micros();
        format!("copy_{micros}.dump")
    }

    /// The folder where copies live.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Lists copies in the folder, ordered by taken_at (oldest first).
    pub fn list(&self) -> io::Result<Vec<DatedCopy>> {
        match std::fs::read_dir(&self.folder) {
            Ok(entries) => {
                let mut copies: Vec<DatedCopy> = entries
                    .filter_map(|entry| {
                        let entry = entry.ok()?;
                        let name = entry.file_name().into_string().ok()?;
                        parse_copy_name(&name).map(|taken_at| DatedCopy { taken_at, name })
                    })
                    .collect();
                copies.sort_by_key(|c| c.taken_at.as_unix_micros());
                Ok(copies)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    /// Expires copies older than the retention, unless frozen. Returns the number expired.
    pub fn expire(&self, frozen: bool) -> io::Result<ExpireResult> {
        if frozen {
            return Ok(ExpireResult { expired: 0 });
        }
        let copies = self.list()?;
        let now = self.clock.now_utc();
        let retention = self.settings.retention();
        let mut expired = 0u64;
        for copy in &copies {
            let age = match now.checked_duration_since(copy.taken_at) {
                Some(d) => d,
                None => continue,
            };
            if age > retention {
                std::fs::remove_file(self.folder.join(&copy.name))?;
                expired += 1;
            }
        }
        Ok(ExpireResult { expired })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpireResult {
    pub expired: u64,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn parse_copy_name(name: &str) -> Option<Timestamp> {
    let stem = name.strip_prefix("copy_")?.strip_suffix(".dump")?;
    let micros: i64 = stem.parse().ok()?;
    Some(Timestamp::from_unix_micros(micros))
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use sc_clock::ManualClock;

    fn ts(micros: i64) -> Timestamp {
        Timestamp::from_unix_micros(micros)
    }

    fn clock_at(micros: i64) -> Arc<ManualClock> {
        Arc::new(ManualClock::new(ts(micros)))
    }

    fn day_micros(days: u64) -> i64 {
        (days * 86_400 * 1_000_000) as i64
    }

    fn settings_with_delay_days(delay_days: u64, margin_days: u64) -> DatedCopySettings {
        DatedCopySettings {
            removal_delay: Duration::from_secs(delay_days * 86_400),
            margin: Duration::from_secs(margin_days * 86_400),
            interval: DAY,
        }
    }

    fn make_copy(folder: &Path, taken_at: Timestamp) {
        let name = format!("copy_{}.dump", taken_at.as_unix_micros());
        std::fs::write(folder.join(name), b"fake dump").unwrap();
    }

    #[test]
    fn too_short_retention_refused() {
        let s = DatedCopySettings {
            removal_delay: Duration::from_secs(30 * 86_400),
            margin: Duration::from_secs(0),
            interval: DAY,
        };
        assert!(s.checked().is_err());
    }

    #[test]
    fn exact_one_day_margin_accepted() {
        let s = settings_with_delay_days(30, 1);
        assert!(s.checked().is_ok());
    }

    #[test]
    fn expiry_removes_only_old_copies() {
        // Arrange
        let base = day_micros(100);
        let now = base + day_micros(38);
        let clock = clock_at(now);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7); // retention = 37 days
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        // day 100 → age 38 days → expired (> 37)
        make_copy(&folder, ts(base));
        // day 101 → age 37 days → expired (> 37, since 37*86400*1e6 > 37*86400*1e6 is false,
        // but we need to be precise: 38 days - 1 day = exactly 37 days, not > 37)
        // Actually day_micros(100) + day_micros(1) = day 101, age = 38-1 = 37 days exactly.
        // 37 days > 37 days is false, so NOT expired. Let me re-think.
        // Age > retention means strictly greater. 37 days == 37 days, so not expired.
        make_copy(&folder, ts(base + day_micros(1)));
        // day 102 → age 36 days → not expired
        make_copy(&folder, ts(base + day_micros(2)));
        // day 137 → age 1 day → not expired
        make_copy(&folder, ts(base + day_micros(37)));

        // Act
        let result = mgr.expire(false).unwrap();

        // Assert: only the first copy (38 days old) is expired
        assert_eq!(result.expired, 1);
        let remaining = mgr.list().unwrap();
        assert_eq!(remaining.len(), 3);
    }

    #[test]
    fn nothing_expires_during_stop() {
        // Arrange
        let base = day_micros(100);
        let now = base + day_micros(50);
        let clock = clock_at(now);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7);
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        make_copy(&folder, ts(base)); // 50 days old, normally expired

        // Act
        let result = mgr.expire(true).unwrap();

        // Assert
        assert_eq!(result.expired, 0);
        assert_eq!(mgr.list().unwrap().len(), 1);
    }

    #[test]
    fn should_take_when_no_copies() {
        // Arrange
        let clock = clock_at(day_micros(100));
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7);
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        // Act & Assert
        assert!(mgr.should_take().unwrap());
    }

    #[test]
    fn should_take_after_interval() {
        // Arrange
        let base = day_micros(100);
        let clock = clock_at(base + day_micros(2));
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7);
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        make_copy(&folder, ts(base)); // 2 days ago, interval is 1 day

        // Act & Assert
        assert!(mgr.should_take().unwrap());
    }

    #[test]
    fn should_not_take_within_interval() {
        // Arrange
        let base = day_micros(100);
        let half_day = 86_400i64 * 1_000_000 / 2;
        let clock = clock_at(base + half_day);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7);
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        make_copy(&folder, ts(base)); // half a day ago

        // Act & Assert
        assert!(!mgr.should_take().unwrap());
    }

    #[test]
    fn waiting_file_always_has_older_copy() {
        // A file removed within the delay (30 days) must have a copy older than it.
        // If daily copies are taken and kept for 37 days, a file removed on day X
        // has copies from days X-1 through X-37 (at least). The copy from day X-1 is
        // before the removal, and it stays for 37 days (until day X+36), which is well
        // past the removal delay (day X+30).
        //
        // This test verifies that a copy from before a removal survives until the removal
        // delay expires.
        let base = day_micros(100);
        let removal_day = base + day_micros(30); // file removed on day 130
        let delay_expires = removal_day + day_micros(30); // removal delay expires day 160
        let clock = clock_at(delay_expires);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7);
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        // The copy taken the day before removal: day 129
        let copy_before_removal = removal_day - day_micros(1);
        make_copy(&folder, ts(copy_before_removal));

        // On day 160 this copy is 31 days old (160-129=31). Retention is 37 days.
        let result = mgr.expire(false).unwrap();
        assert_eq!(
            result.expired, 0,
            "copy from before removal must survive until delay expires"
        );
    }

    #[test]
    fn continuous_removals_covered() {
        // Copies of ages 1, 36, 37, and 38 days with default settings (retention 37 days).
        let now = day_micros(200);
        let clock = clock_at(now);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("copies");
        std::fs::create_dir_all(&folder).unwrap();

        let settings = settings_with_delay_days(30, 7);
        let mgr = DatedCopyManager::new(clock, settings, &folder).unwrap();

        make_copy(&folder, ts(now - day_micros(1))); // 1 day old
        make_copy(&folder, ts(now - day_micros(36))); // 36 days old
        make_copy(&folder, ts(now - day_micros(37))); // 37 days old — exactly at retention
        make_copy(&folder, ts(now - day_micros(38))); // 38 days old — over retention

        let result = mgr.expire(false).unwrap();

        // Only the 38-day copy is expired (> 37 strictly)
        assert_eq!(result.expired, 1);
        let remaining = mgr.list().unwrap();
        assert_eq!(remaining.len(), 3);
    }
}
