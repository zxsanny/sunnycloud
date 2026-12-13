//! `BackupStatus`: what the checkpoint says about the backup now (`backup_core.md` § Types). It holds counts and
//! error texts only, so no token can reach it.

use crate::checkpoint::{ACCESS_LEVEL_KEY, AssetStore, DbError, VISIBLE_NOW_KEY};
use crate::outcome::PauseReason;
use crate::source::AccessLevel;
use crate::trust::ServerTrust;

/// Assets that ended without an upload, by reason. `failed` is the end state of an unexpected error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SkippedCounts {
    pub gone: u64,
    pub name: u64,
    pub size: u64,
    pub failed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LastError {
    pub message: String,
    /// The server's request id, or an id the log line of the same failure carries.
    pub correlation_id: String,
}

/// Bytes on the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct StorageUse {
    pub used: u64,
    pub total: u64,
}

/// `visible = uploaded + pending + skipped.gone + skipped.name + skipped.size + skipped.failed` at every read.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BackupStatus {
    /// Every asset a run ever listed, so it stays as high after the access or the albums are narrowed.
    pub visible: u64,
    /// How many assets the host showed at the start of the last run; `None` before the first run. Under limited
    /// access it is the number the user is shown (AC-53).
    pub visible_now: Option<u64>,
    pub uploaded: u64,
    pub pending: u64,
    pub paused: Option<PauseReason>,
    pub skipped: SkippedCounts,
    pub last_error: Option<LastError>,
    /// `Full` until a run has read the host's access level.
    pub access_level: AccessLevel,
    /// The last original a run opened could only be read with its location data removed.
    pub location_redacted: bool,
    /// The end of the last `Completed` run in Unix milliseconds, also when that run found nothing new.
    pub last_backup_ms: Option<i64>,
    pub account_name: Option<String>,
    /// Only while the backup is paused because the account's own storage is full.
    pub storage: Option<StorageUse>,
    /// Who vouches for the server of the session, as of the last connection to it.
    pub server_trust: Option<ServerTrust>,
    /// How many of `pending` were not on the phone at their last try (iCloud, `needs_download`); 0 on Android.
    #[cfg_attr(feature = "uniffi", uniffi(default = 0))]
    pub needs_download: u64,
    /// How many of `pending` had no room for their copy at their last try (iOS, `needs_space`); 0 on Android.
    #[cfg_attr(feature = "uniffi", uniffi(default = 0))]
    pub needs_space: u64,
}

impl BackupStatus {
    pub(crate) fn read(assets: &AssetStore) -> Result<Self, DbError> {
        let counts = assets.counts()?;
        let paused = assets
            .paused()?
            .map(|text| PauseReason::from_text(&text).ok_or(DbError::Malformed("pause reason")))
            .transpose()?;
        let access_level = assets
            .cursor_text(ACCESS_LEVEL_KEY)?
            .map(|text| AccessLevel::from_text(&text).ok_or(DbError::Malformed("access level")))
            .transpose()?
            .unwrap_or(AccessLevel::Full);
        Ok(Self {
            visible: counts.visible,
            visible_now: assets
                .cursor_text(VISIBLE_NOW_KEY)?
                .map(|text| {
                    text.parse()
                        .map_err(|_| DbError::Malformed("visible count"))
                })
                .transpose()?,
            uploaded: counts.uploaded,
            pending: counts.pending,
            paused,
            skipped: SkippedCounts {
                gone: counts.gone,
                name: counts.name,
                size: counts.size,
                failed: counts.failed,
            },
            last_error: assets.last_error()?.map(|stored| LastError {
                message: stored.message,
                correlation_id: stored.correlation_id,
            }),
            access_level,
            location_redacted: assets.location_redacted()?.unwrap_or(false),
            last_backup_ms: assets.last_backup()?,
            account_name: assets.account_name()?,
            storage: assets
                .storage()?
                .map(|(used, total)| StorageUse { used, total }),
            server_trust: assets
                .server_trust()?
                .map(|text| ServerTrust::from_text(&text).ok_or(DbError::Malformed("server trust")))
                .transpose()?,
            needs_download: assets.waiting_download_count()?,
            needs_space: assets.waiting_space_count()?,
        })
    }
}
