//! `DriveImport` 0x25 of `realtime.md` (AZ-4725): where the person's Google Drive import stands, pushed to the
//! sockets of the run's account from 03's announcements (`DriveImportNotifier`). Kept apart from `frames.rs` for
//! size; the same packbin rules apply (the scheme in a `thread_local!`, plain functions, nothing across an `.await`).

use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use contracts::{DriveImportProgress, DriveImportSubscription, DriveRunFailure, DriveRunState};
use packbin::{
    MapScheme, PackError, Value, Values, bytes, flags, insert, list, pack, u8, u32, u64, utf8,
};
use uuid::Uuid;

/// Server to client, in the free core range.
pub(super) const DRIVE_IMPORT: u8 = 0x25;

/// Field ids are the position of a value, and a list takes none: the flags after the two lists are anchored at 8.
fn scheme() -> MapScheme {
    MapScheme::new(
        i32::from(DRIVE_IMPORT),
        vec![
            bytes("run_id", 16),
            u8("state"),
            u8("failure"),
            u64("files_total"),
            u64("files_done"),
            u64("bytes_total"),
            u64("bytes_done"),
            u64("skipped"),
            list("skipped_paths", utf8("path")),
            list("skipped_reasons", utf8("reason")),
            flags(8, "present", vec![u32("time_left_s"), u64("free_bytes")]),
        ],
    )
}

thread_local! {
    static SCHEME: MapScheme = scheme();
}

/// `DriveImport.state`: 1 planning, 2 running, 3 paused, 4 syncing, 5 done, 6 cancelled, 7 failed.
const fn state_number(state: DriveRunState) -> u8 {
    match state {
        DriveRunState::Planning => 1,
        DriveRunState::Running => 2,
        DriveRunState::Paused => 3,
        DriveRunState::Syncing => 4,
        DriveRunState::Done => 5,
        DriveRunState::Cancelled => 6,
        DriveRunState::Failed => 7,
    }
}

/// `DriveImport.failure`: 0 none, then the failures in the contract's order.
const fn failure_number(failure: Option<&DriveRunFailure>) -> u8 {
    match failure {
        None => 0,
        Some(DriveRunFailure::NoSpace { .. }) => 1,
        Some(DriveRunFailure::QuotaExceeded) => 2,
        Some(DriveRunFailure::StorageFull) => 3,
        Some(DriveRunFailure::ReconnectNeeded) => 4,
        Some(DriveRunFailure::Disconnected) => 5,
        Some(DriveRunFailure::TargetInVault) => 6,
        Some(DriveRunFailure::TargetNotAFolder) => 7,
        Some(DriveRunFailure::TreeChanged) => 8,
        Some(DriveRunFailure::AccountNotActive) => 9,
        Some(DriveRunFailure::ListingRefused) => 10,
        Some(DriveRunFailure::DriveTooLarge) => 11,
    }
}

/// Whole seconds, rounded up so that a copy under way never shows no time left.
fn seconds(left: Duration) -> u32 {
    let whole = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    u32::try_from(whole).unwrap_or(u32::MAX)
}

pub(super) fn encode_drive_import(progress: &DriveImportProgress) -> Result<Vec<u8>, PackError> {
    let mut values = Values::new();
    let mut put = |name: &str, value: Value| insert(&mut values, name, Some(value));
    put("run_id", Value::Bytes(progress.run.as_bytes().to_vec()));
    put("state", Value::U8(state_number(progress.state)));
    put(
        "failure",
        Value::U8(failure_number(progress.failure.as_ref())),
    );
    put("files_total", Value::U64(progress.files_total));
    put("files_done", Value::U64(progress.files_done));
    put("bytes_total", Value::U64(progress.bytes_total));
    put("bytes_done", Value::U64(progress.bytes_done));
    put("skipped", Value::U64(progress.skipped));
    let texts = |text: fn(&contracts::DriveSkippedFile) -> &String| {
        let items = progress
            .first_skipped
            .iter()
            .map(|file| Value::Str(text(file).clone()));
        Value::List(items.collect())
    };
    put("skipped_paths", texts(|file| &file.path));
    put("skipped_reasons", texts(|file| &file.reason));
    if let Some(left) = progress.time_left {
        put("time_left_s", Value::U32(seconds(left)));
    }
    if let Some(free) = progress.free_bytes {
        put("free_bytes", Value::U64(free));
    }
    SCHEME.with(|scheme| pack(scheme, &values))
}

/// Resolves with the next announcement of the process; never when nothing announces them.
pub(super) async fn next_drive_import(
    imports: &mut Option<Box<dyn DriveImportSubscription>>,
) -> Arc<DriveImportProgress> {
    match imports {
        Some(subscription) => subscription.next().await,
        None => pending().await,
    }
}

/// An announcement about a run of `account` is this socket's `DriveImport` frame; another account's is not.
pub(super) fn drive_import_frame(
    account: Uuid,
    progress: &DriveImportProgress,
) -> Result<Option<Vec<u8>>, PackError> {
    if progress.account != account {
        return Ok(None);
    }
    encode_drive_import(progress).map(Some)
}

#[cfg(test)]
mod tests;
