//! AC-3: committed files, previews and transcodes and retained replaced or deleted files are all copied; an upload in
//! progress and a file collected at once are not.

use contracts::GcReason;

use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn every_stored_file_but_an_upload_in_progress_is_held_when_the_copy_is_complete() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let user_file = env.committed(&data(10, 40_000)).await;
    let preview = env.committed(&data(11, 9_000)).await;
    env.derived(preview, "preview").await;
    let transcode = env.committed(&data(12, 120_000)).await;
    env.derived(transcode, "transcode").await;
    let replaced = env.committed(&data(13, 30_000)).await;
    env.queue(replaced, GcReason::Replaced).await;
    let deleted = env.committed(&data(14, 30_000)).await;
    env.queue(deleted, GcReason::Deleted).await;
    let collected = env.committed(&data(15, 30_000)).await;
    env.queue(collected, GcReason::DerivedRemoved).await;
    let in_progress = env.uploading(50_000).await;
    let engine = env.engine(&ds, settings());

    // Act
    let report = engine.copy_step(100).await.expect("copy");
    let complete = engine.copy_step(100).await.expect("nothing left");

    // Assert
    assert_eq!(report.verified, 5);
    assert_eq!(complete.verified, 0);
    for blob_id in [user_file, preview, transcode, replaced, deleted] {
        assert!(ds.holds(&env, blob_id).await, "{blob_id} held");
    }
    for blob_id in [collected, in_progress] {
        assert!(!ds.holds(&env, blob_id).await, "{blob_id} not held");
        assert!(
            !ds.link.fetched_ids().contains(&blob_id),
            "{blob_id} never asked for"
        );
    }
    drop((engine, ds));
    env.finish().await;
}
