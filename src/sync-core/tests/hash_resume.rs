//! AC-2, AC-3 and the Io clause of AZ-3961: resume reads only the blocks after the saved state, the state is
//! handed to the host every 32 blocks, and an I/O error leaves the last handed state valid.

mod connect_support;
mod hash_support;
mod request_support;
mod support;
mod tree_support;

use std::sync::Arc;

use hash_support::{BLOCK, GeneratedSource, KEY, Progress, SpyStore, checkpoint_into};
use support::Script;
use sync_core::{SyncApi, SyncError, UploadState};
use sync_core_proto::ResumeHashState;
use tree_support::connected;

const BLOCKS: u64 = 100;

fn hundred_blocks() -> GeneratedSource {
    GeneratedSource::new(BLOCKS * BLOCK)
}

/// AC-3: the state reaches the host after blocks 32, 64 and 96 of 100 on a fresh run, at the multiples of 32 of the
/// whole file on a run resumed at block 40, and a store that fails does not fail the hash.
#[tokio::test]
async fn the_state_is_handed_to_the_host_at_multiples_of_32_for_every_start_and_store() {
    // Arrange
    let (api, _fixture) = connected(Script::new()).await;
    let fresh_store = SpyStore::new();
    let resumed_store = SpyStore::new();
    let failing_store = SpyStore::failing();

    // Act
    let hashed = api
        .hash_file(
            Arc::new(hundred_blocks()),
            None,
            Progress::new(),
            checkpoint_into(&fresh_store),
        )
        .await
        .expect("case fresh run: a full hash");
    let state = ResumeHashState::from_hashes(hashed.block_hashes[..40].to_vec());
    api.hash_file(
        Arc::new(hundred_blocks()),
        Some(state),
        Progress::new(),
        checkpoint_into(&resumed_store),
    )
    .await
    .expect("case resumed at 40: a resumed hash");
    let with_failing_store = api
        .hash_file(
            Arc::new(hundred_blocks()),
            None,
            Progress::new(),
            checkpoint_into(&failing_store),
        )
        .await;

    // Assert
    let saved = fresh_store.saved();
    let sizes: Vec<usize> = saved.iter().map(|(_, c)| c.block_hashes.len()).collect();
    assert_eq!(sizes, vec![32, 64, 96], "case fresh run: hand-over sizes");
    for (key, checkpoint) in &saved {
        assert_eq!(key, KEY, "case fresh run: key");
        assert_eq!(
            checkpoint.state,
            UploadState::Hashing,
            "case fresh run: state"
        );
        assert_eq!(checkpoint.file_hash, None, "case fresh run: file hash");
        assert_eq!(checkpoint.session_id, None, "case fresh run: session id");
        let n = checkpoint.block_hashes.len();
        assert_eq!(
            checkpoint.block_hashes[..],
            hashed.block_hashes[..n],
            "case fresh run: hashes"
        );
    }
    let resumed_sizes: Vec<usize> = resumed_store
        .saved()
        .iter()
        .map(|(_, c)| c.block_hashes.len())
        .collect();
    assert_eq!(
        resumed_sizes,
        vec![64, 96],
        "case resumed at 40: hand-over sizes"
    );
    assert_eq!(
        with_failing_store
            .expect("case failing store: hashing goes on")
            .block_hashes
            .len(),
        100,
        "case failing store: block count"
    );
    assert_eq!(
        failing_store.saved().len(),
        3,
        "case failing store: every hand-over was tried"
    );
}

/// AC-2 and the Io clause: a resume reads only the blocks after the saved state and equals a full hash, and a run
/// stopped by an I/O error resumes from the last state it handed to the host.
#[tokio::test]
async fn a_resume_reads_only_the_blocks_after_the_state_whether_saved_or_handed_over() {
    // Arrange
    let (api, _fixture) = connected(Script::new()).await;
    let store = SpyStore::new();
    let full = api
        .hash_file(
            Arc::new(hundred_blocks()),
            None,
            Progress::new(),
            checkpoint_into(&SpyStore::new()),
        )
        .await
        .expect("a full hash");
    let from_full = Arc::new(hundred_blocks());
    let broken = Arc::new(hundred_blocks().failing_at_read(70));
    let from_handed = Arc::new(hundred_blocks());

    // Act
    let resumed_full = api
        .hash_file(
            from_full.clone(),
            Some(ResumeHashState::from_hashes(
                full.block_hashes[..64].to_vec(),
            )),
            Progress::new(),
            checkpoint_into(&SpyStore::new()),
        )
        .await
        .expect("case state of a full hash: the resumed hash");
    let first = api
        .hash_file(broken, None, Progress::new(), checkpoint_into(&store))
        .await;
    let saved = store.saved();
    let last = saved.last().expect("a state was handed over").1.clone();
    let resumed_handed = api
        .hash_file(
            from_handed.clone(),
            Some(ResumeHashState::from_hashes(last.block_hashes.clone())),
            Progress::new(),
            checkpoint_into(&SpyStore::new()),
        )
        .await
        .expect("case state handed to the host: the resumed hash");

    // Assert
    let expected_offsets: Vec<u64> = (64..BLOCKS).map(|block| block * BLOCK).collect();
    assert_eq!(
        from_full.read_offsets(),
        expected_offsets,
        "case state of a full hash: offsets read"
    );
    assert_eq!(
        resumed_full, full,
        "case state of a full hash: equals a full hash"
    );
    assert_eq!(
        first,
        Err(SyncError::Io {
            kind: std::io::ErrorKind::PermissionDenied
        }),
        "case state handed to the host: the first run's error"
    );
    assert_eq!(
        last.block_hashes.len(),
        64,
        "case state handed to the host: the last valid state is block 64"
    );
    assert_eq!(
        from_handed.read_offsets().len(),
        36,
        "case state handed to the host: blocks read"
    );
    assert_eq!(
        resumed_handed.block_hashes[..64],
        last.block_hashes[..],
        "case state handed to the host: the resumed hashes start with the state"
    );
}

/// A resume state that cannot belong to the source is refused before any block is read.
#[tokio::test]
async fn a_resume_state_that_cannot_belong_to_the_source_is_refused_before_any_read() {
    // Arrange
    let (api, _fixture) = connected(Script::new()).await;
    let full = api
        .hash_file(
            Arc::new(hundred_blocks()),
            None,
            Progress::new(),
            checkpoint_into(&SpyStore::new()),
        )
        .await
        .expect("a full hash");
    let too_long = ResumeHashState::from_hashes(full.block_hashes[..90].to_vec());
    let shorter = Arc::new(GeneratedSource::new(50 * BLOCK));
    let undescribed = ResumeHashState {
        blocks_done: 5,
        block_hashes: Vec::new(),
    };
    let whole = Arc::new(hundred_blocks());

    // Act
    let more_blocks_than_the_file = api
        .hash_file(
            shorter.clone(),
            Some(too_long),
            Progress::new(),
            checkpoint_into(&SpyStore::new()),
        )
        .await;
    let not_describing_its_blocks = api
        .hash_file(
            whole.clone(),
            Some(undescribed),
            Progress::new(),
            checkpoint_into(&SpyStore::new()),
        )
        .await;

    // Assert
    assert_eq!(
        more_blocks_than_the_file,
        Err(SyncError::SourceChanged),
        "case more blocks than the file has: a changed source"
    );
    assert!(
        shorter.read_offsets().is_empty(),
        "case more blocks than the file has: nothing was read"
    );
    assert_eq!(
        not_describing_its_blocks,
        Err(SyncError::Io {
            kind: std::io::ErrorKind::InvalidInput
        }),
        "case a state that does not describe its own blocks: refused"
    );
    assert!(
        whole.read_offsets().is_empty(),
        "case a state that does not describe its own blocks: nothing was read"
    );
}
