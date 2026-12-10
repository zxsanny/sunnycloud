//! AC-2 of AZ-3967: the in-memory checkpoint store is consistent under concurrent use.

use std::collections::BTreeSet;
use std::thread;

use sync_core::{
    BatchRecord, CheckpointStore, MemoryCheckpointStore, UploadCheckpoint, UploadState,
};
use sync_core_proto::{BatchEntry, FileHash, Hash32};
use uuid::Uuid;

fn checkpoint(seed: u8, state: UploadState) -> UploadCheckpoint {
    UploadCheckpoint {
        session_id: Some(Uuid::from_u128(u128::from(seed))),
        block_hashes: vec![Hash32::from_bytes([seed; 32])],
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
            name: "entry".to_owned(),
            base_revision: None,
            file_hash: FileHash::from_bytes([7; 32]),
            client_mtime: None,
            client_meta: None,
            import_hint: None,
        }],
    }
}

#[test]
fn eight_threads_see_their_own_last_saved_values_and_exactly_the_uncleared_batches() {
    let store = MemoryCheckpointStore::new();
    const PER_THREAD: u128 = 50;

    thread::scope(|scope| {
        for t in 0..8u8 {
            let store = &store;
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
                    if i % 10 == 9 {
                        store.clear(&key).expect("clear");
                        assert_eq!(store.load(&key).expect("load"), None);
                    }
                }
            });
        }
    });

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
    for t in 0..8u8 {
        assert_eq!(store.load(&format!("file-{t}")).expect("load"), None);
    }
}
