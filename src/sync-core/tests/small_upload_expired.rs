//! A batch whose answer was lost and whose receipt has expired: the folder says what was committed
//! (`client_protocol.md` 2.4), so nothing is sent twice.

mod batch_support;
mod connect_support;
mod request_support;
mod support;

use std::sync::Arc;
use std::time::Duration;

use batch_support::{Fake, FakeConfig, RecordingSink, SpyStore, Timeline, files, restart, start};
use sc_error::ErrorCode;
use support::Fixture;
use sync_core::{BatchOutcome, CheckpointStore, HttpSyncClient, SmallFile};
use sync_core_proto::EntryResult;

struct Lost {
    fake: Arc<Fake>,
    _fixture: Fixture,
    client: HttpSyncClient,
    store: Arc<SpyStore>,
    sink: Arc<RecordingSink>,
    files: Vec<SmallFile>,
}

/// 250 files are committed, the client is killed before the answer, and the receipt expires.
async fn lost_answer() -> Lost {
    let timeline = Timeline::default();
    let (fake, fixture, client) = start(FakeConfig::default(), &timeline).await;
    let files = files(1, 250, 64);
    let store = SpyStore::new(&timeline);
    let committed = fake.notify_after_commit(Duration::from_millis(500));
    tokio::select! {
        result = client.upload_small(files.clone(), store.clone(), RecordingSink::new(&timeline)) => {
            panic!("the run ended before its answer was lost: {result:?}");
        }
        () = committed.notified() => {}
    }
    drop(client);
    fake.expire_receipts();
    let client = restart(&fixture).await;
    Lost {
        fake,
        _fixture: fixture,
        client,
        store,
        sink: RecordingSink::new(&timeline),
        files,
    }
}

impl Lost {
    async fn replay(&self) -> bool {
        let replay = self
            .client
            .resume_batches(self.store.clone(), self.sink.clone());
        replay.await.is_ok()
    }

    /// The results of the replayed batch, in the order of the files.
    fn results(&self) -> Vec<EntryResult> {
        let reports = self.sink.reports();
        assert_eq!(reports.len(), 1);
        match &reports[0].outcome {
            BatchOutcome::Committed(result) => result.entries.clone(),
            BatchOutcome::IdReused => panic!("the batch is answered"),
        }
    }
}

fn is_gone(result: &EntryResult) -> bool {
    matches!(result, EntryResult::EntryError { code } if code == "upload_session_gone")
}

#[tokio::test]
async fn files_the_folder_holds_are_committed_and_not_sent_again() {
    // Arrange
    let lost = lost_answer().await;

    // Act
    let replayed = lost.replay().await;

    // Assert
    assert!(replayed);
    let expected: Vec<_> = lost
        .files
        .iter()
        .map(|file| EntryResult::Committed {
            node_id: file.entry.staged_key,
            revision_id: file.entry.staged_key,
            conflict_copy: None,
        })
        .collect();
    assert_eq!(lost.results(), expected);
    assert_eq!(lost.fake.file_count(), 250);
    assert!(lost.store.load_batches().expect("store reads").is_empty());
}

#[tokio::test]
async fn a_file_that_is_missing_or_has_other_content_is_still_gone() {
    // Arrange
    let lost = lost_answer().await;
    let key = |index: usize| lost.files[index].entry.staged_key;
    lost.fake.remove(key(3));
    lost.fake.replace(key(7), lost.files[8].entry.file_hash);

    // Act
    let replayed = lost.replay().await;

    // Assert
    assert!(replayed);
    let results = lost.results();
    let gone: Vec<usize> = (0..results.len())
        .filter(|&index| is_gone(&results[index]))
        .collect();
    assert_eq!(gone, [3, 7]);
}

#[tokio::test]
async fn two_entries_of_one_name_and_content_need_two_files() {
    // Arrange
    let lost = lost_answer().await;
    let batch = lost.store.load_batches().expect("store reads").remove(0);
    let mut twice = batch.clone();
    twice.entries[1].name = twice.entries[0].name.clone();
    twice.entries[1].file_hash = twice.entries[0].file_hash;
    lost.store.save_batch(twice).expect("saved");

    // Act
    let replayed = lost.replay().await;

    // Assert
    assert!(replayed);
    let gone = lost.results().iter().filter(|r| is_gone(r)).count();
    assert_eq!(gone, 1);
}

#[tokio::test]
async fn a_folder_that_is_gone_holds_nothing_and_any_other_failure_keeps_the_batch() {
    // Arrange
    let lost = lost_answer().await;
    lost.fake.refuse_listing(Some(ErrorCode::NotAFolder));

    // Act
    let failed = lost.replay().await;
    let kept = lost.store.load_batches().expect("store reads").len();
    lost.fake.expire_receipts();
    lost.fake.refuse_listing(Some(ErrorCode::NotFound));
    let replayed = lost.replay().await;

    // Assert
    assert!(!failed);
    assert_eq!(kept, 1);
    assert!(replayed);
    assert!(lost.results().iter().all(is_gone));
}
