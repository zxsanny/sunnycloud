//! AC-1, AC-2 and AC-5 of AZ-3963: records are saved before staging, and the batch of a killed run is sent again
//! unchanged; what the server does not have is uploaded by the host in a new batch.

mod batch_support;
mod connect_support;
mod request_support;
mod support;

use std::sync::Arc;
use std::time::Duration;

use batch_support::{
    Event, Fake, FakeConfig, Gate, RecordingSink, SpyStore, Timeline, files, restart, start,
};
use support::Fixture;
use sync_core::{BatchOutcome, BatchReport, CheckpointStore, SmallFile, SyncError};
use sync_core_proto::EntryResult;

#[derive(Clone, Copy)]
enum Kill {
    SaveBatch,
    Stagings(usize),
    CommitSent,
}

struct Killed {
    fake: Arc<Fake>,
    fixture: Fixture,
    timeline: Timeline,
    store: Arc<SpyStore>,
    files: Vec<SmallFile>,
    staged_at_kill: usize,
    reports_at_kill: usize,
}

/// Runs 300 files until `kill`, then drops the client and the run, which is all a killed process leaves.
async fn run_until_killed(kill: Kill) -> Killed {
    let timeline = Timeline::default();
    let (fake, fixture, client) = start(FakeConfig::default(), &timeline).await;
    let files = files(1, 300, 256);
    let sink = RecordingSink::new(&timeline);
    let (reached, store, release) = match kill {
        Kill::SaveBatch => {
            let (gate, release) = Gate::new();
            let reached = Arc::clone(&gate.reached);
            let store = SpyStore::gated_on_first_save(&timeline, gate);
            (reached, store, Some(release))
        }
        Kill::Stagings(count) => (
            fake.notify_after_stagings(count),
            SpyStore::new(&timeline),
            None,
        ),
        Kill::CommitSent => (
            fake.notify_after_commit(Duration::from_millis(500)),
            SpyStore::new(&timeline),
            None,
        ),
    };

    tokio::select! {
        result = client.upload_small(files.clone(), store.clone(), sink.clone()) => {
            panic!("the run ended before the kill point: {result:?}");
        }
        () = reached.notified() => {}
    }
    let staged_at_kill = fake.staged_count();
    let reports_at_kill = sink.reports().len();
    if let Some(release) = release {
        release.send(()).expect("the gated store is waiting");
    }
    drop(client);
    Killed {
        fake,
        fixture,
        timeline,
        store,
        files,
        staged_at_kill,
        reports_at_kill,
    }
}

/// What a restarted host does: finish the saved batches, then upload the files the server does not have.
async fn replay_after(kill: Kill) -> (Killed, Arc<RecordingSink>) {
    // Arrange
    let killed = run_until_killed(kill).await;
    let records = killed.store.load_batches().expect("store reads");
    assert_eq!(records.len(), 1, "the unfinished record survives the kill");
    assert_eq!(records[0].entries.len(), 300);
    let client = restart(&killed.fixture).await;
    let sink = RecordingSink::new(&killed.timeline);
    let stagings = killed.fake.stage_requests();

    // Act
    client
        .resume_batches(killed.store.clone(), sink.clone())
        .await
        .expect("the replay finishes");
    let staged_by_replay = killed.fake.stage_requests() - stagings;
    let replayed = sink.reports();
    let lost = lost_files(&replayed, &killed.files);
    let skipped = client
        .upload_small(lost, killed.store.clone(), sink.clone())
        .await
        .expect("the lost files go up");

    // Assert
    assert!(skipped.is_empty());
    assert_eq!(staged_by_replay, 0, "the saved batch is sent as it is");
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].commit_id, records[0].commit_id);
    assert_eq!(replayed[0].entries, records[0].entries);
    assert_eq!(killed.fake.file_count(), 300);
    assert!(killed.fake.duplicates().is_empty());
    assert!(killed.store.load_batches().expect("store reads").is_empty());
    let id = records[0].commit_id;
    let report_at = killed.timeline.position(&Event::Report(id));
    let clear_at = killed.timeline.position(&Event::Clear(id));
    assert!(report_at < clear_at, "clear_batch runs after the hand-over");
    (killed, sink)
}

fn lost_files(reports: &[BatchReport], files: &[SmallFile]) -> Vec<SmallFile> {
    let mut lost = Vec::new();
    for report in reports {
        let BatchOutcome::Committed(result) = &report.outcome else {
            panic!("the replay is answered: {:?}", report.outcome);
        };
        assert_eq!(result.entries.len(), report.entries.len());
        for (entry, result) in report.entries.iter().zip(&result.entries) {
            if let EntryResult::EntryError { code } = result {
                assert_eq!(code, "upload_session_gone");
                let file = files
                    .iter()
                    .find(|file| file.entry.staged_key == entry.staged_key);
                lost.push(file.expect("a file of the run").clone());
            }
        }
    }
    lost
}

#[tokio::test]
async fn save_batch_is_recorded_before_every_staging_of_its_members() {
    // Arrange
    let timeline = Timeline::default();
    let config = FakeConfig {
        batch_max_entries: 100,
        ..FakeConfig::default()
    };
    let (fake, _fixture, client) = start(config, &timeline).await;
    let store = SpyStore::new(&timeline);
    let sink = RecordingSink::new(&timeline);

    // Act
    let skipped = client
        .upload_small(files(1, 300, 512), store.clone(), sink.clone())
        .await
        .expect("the run finishes");

    // Assert
    assert!(skipped.is_empty());
    let reports = sink.reports();
    assert_eq!(reports.len(), 3);
    let events = timeline.events();
    for report in &reports {
        let saved = timeline
            .position(&Event::Save(report.commit_id))
            .expect("every batch is saved");
        for entry in &report.entries {
            let staged = events
                .iter()
                .position(|event| *event == Event::Stage(entry.staged_key))
                .expect("every member is staged");
            assert!(
                saved < staged,
                "save_batch precedes the staging of a member"
            );
        }
    }
    assert_eq!(store.saves(), 3);
    assert_eq!(fake.file_count(), 300);
    assert_eq!(fake.bad_hash(), 0, "X-Blake3 is the hash of the body");
    assert!(store.load_batches().expect("store reads").is_empty());
}

#[tokio::test]
async fn files_never_staged_before_the_kill_go_up_in_a_new_batch() {
    // Arrange, Act, Assert
    let (killed, sink) = replay_after(Kill::SaveBatch).await;
    assert_eq!(killed.staged_at_kill, 0, "nothing was staged at the kill");
    assert_eq!(killed.fake.applied(), 2);
    assert_eq!(killed.fake.replayed(), 0);
    assert_eq!(sink.reports()[1].entries.len(), 300);
}

#[tokio::test]
async fn files_staged_before_the_kill_are_committed_and_only_the_others_are_staged_again() {
    // Arrange, Act, Assert
    let (killed, sink) = replay_after(Kill::Stagings(150)).await;
    assert!((150..300).contains(&killed.staged_at_kill));
    assert_eq!(killed.fake.applied(), 2);
    assert!(sink.reports()[1].entries.len() <= 150);
}

#[tokio::test]
async fn a_run_killed_after_the_commit_was_sent_gets_the_stored_response() {
    // Arrange, Act, Assert
    let (killed, sink) = replay_after(Kill::CommitSent).await;
    assert_eq!(killed.reports_at_kill, 0, "the host never got the results");
    assert_eq!(killed.fake.applied(), 1, "the batch is applied once");
    assert_eq!(
        killed.fake.replayed(),
        1,
        "the repeated id gets the stored response"
    );
    assert_eq!(sink.reports().len(), 1, "nothing was left to send again");
}

#[tokio::test]
async fn a_file_edited_after_it_was_hashed_leaves_a_new_batch_before_its_first_commit() {
    // Arrange
    let timeline = Timeline::default();
    let (fake, _fixture, client) = start(FakeConfig::default(), &timeline).await;
    let store = SpyStore::new(&timeline);
    let sink = RecordingSink::new(&timeline);
    let mut files = files(1, 10, 128);
    files[3].source = batch_support::MemSource::new(support::seeded_bytes(999, 128));
    let edited = files[3].entry.clone();

    // Act
    let skipped = client
        .upload_small(files, store.clone(), sink.clone())
        .await
        .expect("the run finishes");

    // Assert
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].entry, edited);
    assert_eq!(skipped[0].error, SyncError::SourceChanged);
    assert!(!timeline.events().contains(&Event::Stage(edited.staged_key)));
    assert_eq!(fake.file_count(), 9);
    assert_eq!(sink.reports()[0].entries.len(), 9);
    assert_eq!(store.saves(), 2, "the record is what the commit sends");
}

#[tokio::test]
async fn files_from_zero_bytes_to_2_mib_take_the_staged_path() {
    // Arrange
    let timeline = Timeline::default();
    let (fake, _fixture, client) = start(FakeConfig::default(), &timeline).await;
    let store = SpyStore::new(&timeline);
    let sink = RecordingSink::new(&timeline);
    let mut all = files(1, 1, 0);
    all.extend(files(2, 1, 2 * 1024 * 1024 - 1));
    all.extend(files(3, 1, 2 * 1024 * 1024));

    // Act
    let skipped = client
        .upload_small(all, store, sink)
        .await
        .expect("the run finishes");

    // Assert
    assert!(skipped.is_empty());
    assert_eq!(fake.file_count(), 3);
    assert_eq!(fake.bad_hash(), 0);
}

#[tokio::test]
async fn a_file_that_grew_beyond_the_staged_limit_is_left_out() {
    // Arrange
    let timeline = Timeline::default();
    let (fake, _fixture, client) = start(FakeConfig::default(), &timeline).await;
    let store = SpyStore::new(&timeline);
    let sink = RecordingSink::new(&timeline);
    let mut all = files(1, 2, 64);
    all[1].source = batch_support::MemSource::new(support::seeded_bytes(1, 2 * 1024 * 1024 + 1));

    // Act
    let skipped = client
        .upload_small(all, store, sink)
        .await
        .expect("the run finishes");

    // Assert
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].error, SyncError::SourceChanged);
    assert_eq!(fake.file_count(), 1);
}
