//! ST-03-2 (AZ-3758 AC-2; AC-7, AC-38): upload-protocol abuse. A `put_block` after the commit is not found, 03 never
//! calls `write_block` for it, and the encrypted file is byte-identical after it. The abuse of a session with
//! acknowledged blocks (wrong hash, wrong lengths, other bytes for an acked index, an index out of range, a zero or
//! huge declared size) is proved by `put_verify.rs` and `start_refusals.rs`.
//!
//! Recorded, not decided here: `declared_size = 0` on the large path has no `UploadError` variant and answers
//! `Unexpected` (`upload_service.md` open item; 11 refuses it as `invalid_request`).

use contracts::UploadError;
use sc_ids::{BLOCK_SIZE, hash_block};

use crate::transfer::commit_support::commit_request;
use crate::transfer::put_support::content;
use crate::transfer::start_support::{MIB, Rig};

#[tokio::test]
async fn put_block_after_commit_is_not_found_and_leaves_the_file_unchanged() {
    // Arrange
    let rig = Rig::new().await;
    let upload = rig
        .upload_bytes("done.bin", "done", content(812, 3 * MIB as usize))
        .await;
    rig.send_all(&upload).await;
    rig.commit(commit_request(&upload, rig.root, "done.bin", None))
        .await
        .expect("committed");
    let file = rig.file_bytes(upload.blob);
    let writes = rig.writer.writes();

    // Act
    let replay = rig.put(&upload, 0).await;
    let other = content(813, BLOCK_SIZE);
    let (rewrite, _) = rig
        .put_raw(upload.id, 0, hash_block(&other), &other, other.len() as u64)
        .await;

    // Assert
    for result in [replay, rewrite] {
        assert!(
            matches!(result, Err(UploadError::UploadNotFound)),
            "{result:?}"
        );
    }
    assert_eq!(rig.file_bytes(upload.blob), file);
    assert_eq!(rig.writer.writes(), writes);
    rig.finish().await;
}
