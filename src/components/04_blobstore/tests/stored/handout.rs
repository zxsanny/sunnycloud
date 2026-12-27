//! AC-1: the stored form, whole and in byte ranges, equals the file on the volume; a range past the end is refused,
//! and nothing new appears on the volume while it is handed out.

use std::fs;

use contracts::{BlobError, StoredBlobs as _};
use uuid::Uuid;

use crate::stored::kit::{data_server, folder_names, read_stored};
use crate::stored::support::{MIB, Rig, data, range};

#[tokio::test(flavor = "multi_thread")]
async fn the_stored_form_whole_and_in_ranges_equals_the_file_and_a_range_past_the_end_is_refused() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let mut blobs = Vec::new();
    for (seed, size) in [(0x01, 0), (0x02, 1000), (0x03, 3 * MIB + 17)] {
        blobs.push(rig.store(&data(seed, size)).await.blob_id);
    }

    for blob_id in blobs {
        let file = fs::read(rig.path(blob_id)).expect("stored file");
        let len = file.len();
        let names_before = folder_names(&rig, blob_id);

        // Act
        let stored_len = stored.stored_len(blob_id).await.expect("stored length");
        let whole = read_stored(&stored, blob_id, None).await.expect("whole");
        let first = read_stored(&stored, blob_id, range(0, 9))
            .await
            .expect("first");
        let middle = read_stored(&stored, blob_id, range(len / 3, len / 2))
            .await
            .expect("middle");
        let last = read_stored(&stored, blob_id, range(len - 7, len - 1))
            .await
            .expect("last");
        let across_end = stored.open_stored(blob_id, range(len - 1, len)).await;
        let past_end = stored.open_stored(blob_id, range(len, len + 10)).await;

        // Assert
        assert_eq!(stored_len, len as u64);
        assert_eq!(whole, file);
        assert_eq!(first, file[..10]);
        assert_eq!(middle, file[len / 3..=len / 2]);
        assert_eq!(last, file[len - 7..]);
        assert!(matches!(across_end, Err(BlobError::RangeNotSatisfiable)));
        assert!(matches!(past_end, Err(BlobError::RangeNotSatisfiable)));
        assert_eq!(folder_names(&rig, blob_id), names_before);
    }
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_absent_file_is_blob_missing() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let absent = Uuid::new_v4();

    // Act
    let len = stored.stored_len(absent).await;
    let opened = stored.open_stored(absent, None).await;

    // Assert
    assert!(matches!(len, Err(BlobError::BlobMissing)));
    assert!(matches!(opened, Err(BlobError::BlobMissing)));
    drop(stored);
    rig.finish().await;
}
