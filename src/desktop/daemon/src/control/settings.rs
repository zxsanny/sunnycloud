use ipc_schema::{ControlError, Settings, SettingsPatch};
use serde::{Deserialize, Serialize};

use super::Pace;
use crate::local_index::{IndexError, LocalIndexStore};

const KEY: &str = "settings";
/// `bandwidth_limit` is in KB/s, as the window shows it.
const KB: u64 = 1000;
/// The default share of one core, and what "go easy on the first scan" means in the window.
const EASY: f64 = 0.25;
const SHARES: std::ops::RangeInclusive<f64> = 0.01..=1.0;

/// The settings the daemon keeps itself. The start at sign-in is kept by the system.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Stored {
    /// 0 is no limit.
    bandwidth_limit: u64,
    /// Share of one core.
    hash_throttle: f64,
    pub(super) tray: bool,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            bandwidth_limit: 0,
            hash_throttle: EASY,
            tray: true,
        }
    }
}

impl Stored {
    pub(super) fn load(index: &LocalIndexStore) -> Result<Self, IndexError> {
        let Some(text) = index.meta_get(KEY)? else {
            return Ok(Self::default());
        };
        Ok(serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::error!(%error, "the stored settings cannot be read; the defaults are used");
            Self::default()
        }))
    }

    pub(super) fn save(&self, index: &LocalIndexStore) -> Result<(), IndexError> {
        let text = serde_json::to_string(self).map_err(|_| IndexError::IndexCorrupt)?;
        index.meta_set(KEY, &text)
    }

    /// All of the patch or, when one value is not valid, nothing.
    pub(super) fn with(mut self, patch: &SettingsPatch) -> Result<Self, ControlError> {
        let invalid = |key: &str| ControlError::SettingInvalid {
            key: key.to_owned(),
        };
        if let Some(limit) = patch.bandwidth_limit {
            limit
                .checked_mul(KB)
                .ok_or_else(|| invalid("bandwidth_limit"))?;
            self.bandwidth_limit = limit;
        }
        if let Some(share) = patch.hash_throttle {
            if !SHARES.contains(&share) {
                return Err(invalid("hash_throttle"));
            }
            self.hash_throttle = share;
        }
        if let Some(tray) = patch.tray {
            self.tray = tray;
        }
        Ok(self)
    }

    pub(super) fn pace(&self) -> Pace {
        Pace {
            bytes_per_second: self.bandwidth_limit.saturating_mul(KB),
            // In range: checked when it was set, and a stored value outside of it becomes the nearest one.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            hash_cpu_share: (self.hash_throttle * 100.0).round().clamp(1.0, 100.0) as u8,
        }
    }

    pub(super) fn view(&self, autostart: bool) -> Settings {
        Settings {
            bandwidth_limit: self.bandwidth_limit,
            hash_throttle: self.hash_throttle,
            autostart,
            tray: self.tray,
        }
    }
}
