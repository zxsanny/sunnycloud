//! AZ-4001 AC-2 (ST-17-4): the app's log file gets no file name and no token from the runs of the wire-error and folder
//! cases, and asset ids only on DEBUG lines.

use mobile_backup::{diagnostics, log_subscriber};
use sync_core::SyncError;
use tracing::level_filters::LevelFilter;

use crate::run_backup::support::log::Capture;
use crate::run_backup::support::phone::Phone;
use crate::run_backup::support::server::ROOT;

const NAME: &str = "SENTINELNAME";

fn name(id: i64) -> String {
    format!("{NAME}_{id}.jpg")
}

#[tokio::test]
async fn the_log_file_of_failing_runs_holds_no_file_name_no_token_and_asset_ids_only_at_debug() {
    // Arrange: DEBUG, the most a build writes
    let (_capture, _everywhere) = Capture::install();
    let logs = tempfile::tempdir().expect("log dir");
    let file = log_subscriber(logs.path(), LevelFilter::DEBUG).expect("log file");
    let _log = tracing::subscriber::set_default(file);
    let phone = Phone::signed_in().await;
    let (_, _, access, refresh) = phone.store.stored().expect("a session");
    for id in 1..=5 {
        phone.source.add_named(id, 1024, &name(id));
    }
    phone.core.refresh().await.expect("connected");
    let (_, api, _) = phone.connector.last();
    api.fail_upload(&name(1), SyncError::NameConflict);
    api.fail_upload(&name(2), SyncError::InvalidName);
    api.fail_hash(3, SyncError::SourceChanged);
    phone.source.vanish_on_open(4);
    api.quota_after(1);

    // Act: the wire errors, then the folder deleted on the web, then a refused session
    let first = phone.run().await;
    api.clear_faults();
    api.raise_quota();
    let server = phone.account.lock().expect("account").0.clone();
    let camera = server
        .state()
        .folder_named(ROOT, "Camera Uploads")
        .expect("camera folder");
    let device = server
        .state()
        .folder_named(camera, "Pixel 9")
        .expect("device folder");
    server.delete_folder(device);
    phone.source.add_named(6, 1024, &name(6));
    let second = phone.run().await;
    phone.source.add_named(7, 1024, &name(7));
    api.fail_upload(&name(7), SyncError::Unauthorized);
    let third = phone.run().await;
    let text = diagnostics(logs.path().to_string_lossy().into_owned());

    // Assert
    assert!(
        text.contains("the run ended"),
        "{first:?} {second:?} {third:?}\n{text}"
    );
    for secret in [NAME, access.as_str(), refresh.as_str()] {
        assert!(!text.contains(secret), "{secret} in the log:\n{text}");
    }
    for line in text.lines().filter(|line| line.contains("asset_id")) {
        assert!(line.contains("DEBUG"), "an asset id above DEBUG: {line}");
    }
}
