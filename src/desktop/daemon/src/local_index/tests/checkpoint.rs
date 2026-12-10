//! The behavioural cases of sync-core's `MemoryCheckpointStore` (tests/host_traits.rs), run against the SQLite store.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;

use sync_core::{BatchRecord, CheckpointStore, UploadCheckpoint, UploadState};
use sync_core_proto::{BatchEntry, FileHash, Hash32};
use uuid::Uuid;

use super::{entry, new_pair, resumable};
use crate::local_index::PairCheckpoints;

fn checkpoint(seed: u8, state: UploadState) -> UploadCheckpoint {
    UploadCheckpoint {
        session_id: Some(Uuid::from_u128(u128::from(seed))),
        block_hashes: vec![
            Hash32::from_bytes([seed; 32]),
            Hash32::from_bytes([seed ^ 1; 32]),
        ],
        file_hash: Some(FileHash::from_bytes([seed; 32])),
        commit_id: Uuid::from_u128(u128::from(seed) << 8),
        state,
    }
}

fn batch(id: u128) -> BatchRecord {
    BatchRecord {
        commit_id: Uuid::from_u128(id),
        entries: vec![BatchEntry {
            staged_key: Uuid::from_u128(id + 1),
            parent: Uuid::from_u128(1),
            name: "entry ü".to_owned(),
            base_revision: Some(Uuid::from_u128(9)),
            file_hash: FileHash::from_bytes([7; 32]),
            client_mtime: Some("2026-11-06T09:11:12.123456Z".to_owned()),
            client_meta: Some(serde_json::json!({"mode": 420})),
            import_hint: None,
        }],
    }
}

#[test]
fn a_checkpoint_round_trips_in_every_state_with_and_without_session_and_hash() {
    // Arrange
    let (_fixture, _, store) = resumable();
    let hashing = UploadCheckpoint {
        session_id: None,
        block_hashes: Vec::new(),
        file_hash: None,
        commit_id: Uuid::from_u128(5),
        state: UploadState::Hashing,
    };

    // Act
    store.save("hashing", hashing.clone()).expect("save");
    store
        .save("uploading", checkpoint(2, UploadState::Uploading))
        .expect("save");
    store
        .save("committing", checkpoint(3, UploadState::Committing))
        .expect("save");

    // Assert
    assert_eq!(store.load("hashing").expect("load"), Some(hashing));
    assert_eq!(
        store.load("uploading").expect("load"),
        Some(checkpoint(2, UploadState::Uploading))
    );
    assert_eq!(
        store.load("committing").expect("load"),
        Some(checkpoint(3, UploadState::Committing))
    );
    assert_eq!(store.load("unknown").expect("load"), None);
}

#[test]
fn a_checkpoint_ends_with_the_stored_result_and_not_with_the_cores_own_clear() {
    // Arrange
    let (fixture, pair, store) = resumable();
    for key in ["a", "b", "c"] {
        store
            .save(key, checkpoint(1, UploadState::Hashing))
            .expect("save");
    }
    store
        .save("a", checkpoint(3, UploadState::Committing))
        .expect("save");

    // Act
    store.clear("a").expect("clear");
    let after_clear = store.load("a").expect("load");
    fixture
        .store
        .finish_upload(&entry(pair, "a", 1))
        .expect("finish");
    let moved = entry(pair, "moved", 2);
    fixture.store.move_entry("b", &moved).expect("move");

    // Assert
    assert_eq!(after_clear, Some(checkpoint(3, UploadState::Committing)));
    assert_eq!(store.load("a").expect("load"), None);
    assert_eq!(store.load("b").expect("load"), None);
    assert!(store.load("c").expect("load").is_some());
    let mut paths: Vec<String> = fixture
        .store
        .entries(pair)
        .expect("entries")
        .into_iter()
        .map(|e| e.rel_path)
        .collect();
    paths.sort();
    assert_eq!(paths, ["a", "moved"]);
}

#[test]
fn a_pair_does_not_see_the_resume_state_of_another_one() {
    // Arrange
    let (fixture, _, first) = resumable();
    let other = fixture.store.add_pair(&new_pair(true)).expect("pair");
    let second = PairCheckpoints::new(Arc::clone(&fixture.store), other);

    // Act
    first.save_batch(batch(10)).expect("save");
    second.save_batch(batch(20)).expect("save");
    second
        .save("Dir/A.txt", checkpoint(1, UploadState::Uploading))
        .expect("save");

    // Assert
    assert_eq!(first.load_batches().expect("load"), [batch(10)]);
    assert_eq!(second.load_batches().expect("load"), [batch(20)]);
    assert_eq!(first.load("Dir/A.txt").expect("load"), None);
    assert!(second.load("dir/a.TXT").expect("load").is_some());
}

#[test]
fn batches_come_back_in_commit_id_order_and_saving_the_same_id_replaces_it() {
    // Arrange
    let (_fixture, _, store) = resumable();
    store.save_batch(batch(30)).expect("save");
    store.save_batch(batch(10)).expect("save");
    store.save_batch(batch(20)).expect("save");
    let mut replacement = batch(20);
    replacement.entries[0].name = "renamed".to_owned();

    // Act
    store.save_batch(replacement.clone()).expect("save");
    store.clear_batch(Uuid::from_u128(30)).expect("clear");
    store
        .clear_batch(Uuid::from_u128(99))
        .expect("clear of a missing batch");

    // Assert
    assert_eq!(
        store.load_batches().expect("load"),
        vec![batch(10), replacement]
    );
}

#[test]
fn eight_threads_see_their_own_last_saved_values_and_exactly_the_uncleared_batches() {
    // Arrange
    let (_fixture, _, store) = resumable();
    let store = &store;
    const PER_THREAD: u128 = 50;

    // Act
    thread::scope(|scope| {
        for t in 0..8u8 {
            scope.spawn(move || {
                let key = format!("file-{t}");
                for i in 0..PER_THREAD {
                    let id = (u128::from(t) << 64) | (i << 8);
                    store.save_batch(batch(id)).expect("save batch");
                    store
                        .save(&key, checkpoint(t, UploadState::Hashing))
                        .expect("save");
                    store
                        .save(
                            &key,
                            checkpoint(t.wrapping_add(100), UploadState::Uploading),
                        )
                        .expect("save");
                    store
                        .save("shared", checkpoint(t, UploadState::Committing))
                        .expect("save");
                    assert_eq!(
                        store.load(&key).expect("load"),
                        Some(checkpoint(t.wrapping_add(100), UploadState::Uploading))
                    );
                    if i % 2 == 0 {
                        store.clear_batch(Uuid::from_u128(id)).expect("clear batch");
                    }
                }
            });
        }
    });

    // Assert
    let kept: BTreeSet<Uuid> = store
        .load_batches()
        .expect("load batches")
        .into_iter()
        .map(|b| b.commit_id)
        .collect();
    let expected: BTreeSet<Uuid> = (0..8u8)
        .flat_map(|t| {
            (0..PER_THREAD)
                .filter(|i| i % 2 == 1)
                .map(move |i| Uuid::from_u128((u128::from(t) << 64) | (i << 8)))
        })
        .collect();
    assert_eq!(kept, expected);
    assert!((0..8u8).any(
        |t| store.load("shared").expect("load") == Some(checkpoint(t, UploadState::Committing))
    ));
}

#[test]
fn a_blocklist_that_is_not_whole_hashes_is_reported_as_a_store_failure() {
    // Arrange
    let (fixture, _, store) = resumable();
    store
        .save("k", checkpoint(1, UploadState::Hashing))
        .expect("save");
    fixture
        .store
        .write(|conn| Ok(conn.execute("UPDATE upload_checkpoint SET blocklist = x'0102'", [])?))
        .expect("damage");

    // Act
    let result = store.load("k");

    // Assert
    assert!(result.is_err());
}
