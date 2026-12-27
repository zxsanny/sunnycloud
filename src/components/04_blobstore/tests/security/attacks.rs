//! ST-04-3 (AC-6): a whole file moved to another blob id is applied to the files of real blobs, then the blob is
//! opened and consumed. No read completes, and no byte of a chunk at or after the first damaged one is returned.
//! The 8 damage cases of IT-04-4 (and the rolled-back file) are proved by `reader/tamper.rs`, one blob's wrapped
//! key used for another by `reader/tamper.rs` and `keyring/wrap.rs`.

use std::fs;

use contracts::BlobError;

use crate::security::kit::{Read, marked, read_all, store};
use crate::security::support::Rig;

const CHUNK: usize = sunnycloud_blobstore::CHUNK_SIZE as usize;
const SIZE: usize = 10 * CHUNK + 1000;

/// No complete read, and only verified plaintext of the chunks before `first` was returned.
fn assert_refused(read: &Read, source: &[u8], first: usize, what: &str) {
    assert!(read.failed(), "{what}: the read completed");
    assert!(
        read.bytes.len() <= first * CHUNK,
        "{what}: {} bytes returned, damage starts at byte {}",
        read.bytes.len(),
        first * CHUNK
    );
    assert_eq!(
        read.bytes[..],
        source[..read.bytes.len()],
        "{what}: bytes differ"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_whole_file_moved_to_another_blob_id_is_corrupt_and_returns_no_byte() {
    // Arrange
    let rig = Rig::new().await;
    let moved = store(&rig, rig.account, &marked(0x81, SIZE)).await;
    let target_source = marked(0x82, SIZE);
    let target = store(&rig, rig.account, &target_source).await;
    fs::copy(rig.path(moved.blob_id), rig.path(target.blob_id)).expect("move the file");

    // Act
    let read = read_all(&rig.reader, target.blob_id, &target).await;

    // Assert
    assert_refused(&read, &target_source, 0, "moved file");
    assert!(matches!(read.open, Some(BlobError::Corrupt)), "{read:?}");
    rig.finish().await;
}
