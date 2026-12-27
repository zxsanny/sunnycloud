//! `volume_usage`: held bytes are the summed lengths of the installed blob files only, free bytes are the volume's,
//! and a blob root that cannot be read is an error.

use std::fs;
use std::sync::Arc;

use contracts::{BlobError, StoredBlobs as _};
use sunnycloud_blobstore::FileStoredBlobs;

use crate::stored::kit::{data_server, rig_config};
use crate::stored::support::{MIB, Rig, data};

#[tokio::test(flavor = "multi_thread")]
async fn held_bytes_are_the_installed_files_only_and_free_bytes_are_left() {
    // Arrange
    let rig = Rig::new().await;
    let stored = data_server(&rig);
    let mut expected: u64 = 0;
    let mut last = None;
    for (seed, size) in [(0x11, 0), (0x12, 5000), (0x13, MIB + 3)] {
        let blob_id = rig.store(&data(seed, size)).await.blob_id;
        expected += fs::metadata(rig.path(blob_id)).expect("blob file").len();
        last = Some(blob_id);
    }
    let blob_path = rig.path(last.expect("a stored blob"));
    let folder = blob_path.parent().expect("blob folder");
    let name = blob_path
        .file_name()
        .expect("blob name")
        .to_string_lossy()
        .into_owned();
    for extra in [
        format!("{name}.stage-0011223344556677"),
        format!("{name}.gc"),
        "notes.txt".to_owned(),
    ] {
        fs::write(folder.join(extra), vec![0_u8; 4096]).expect("extra file");
    }

    // Act
    let usage = stored.volume_usage().await.expect("volume usage");

    // Assert
    assert_eq!(usage.held_bytes, expected);
    assert!(usage.free_bytes > 0);
    drop(stored);
    rig.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_absent_blob_root_is_an_error() {
    // Arrange
    let rig = Rig::new().await;
    let mut config = rig_config(&rig);
    let absent = rig._scratch.0.join("no-such-volume");
    config.blob_root = Some(absent.to_string_lossy().into_owned());
    let stored = FileStoredBlobs::new(&config, Arc::clone(&rig.keyring)).expect("stored blobs");

    // Act
    let usage = stored.volume_usage().await;

    // Assert
    assert!(matches!(usage, Err(BlobError::Io(_))), "{usage:?}");
    drop(stored);
    rig.finish().await;
}
