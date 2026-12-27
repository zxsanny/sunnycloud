//! ST-04-2 (AC-6): bytes are never produced with a wrong or missing master key: a ring of another key opens
//! nothing. Another key refusing the start and a ring lacking the blob's key id are proved by `keyring/start.rs`,
//! `keyring/wrap.rs`, `keyring/rotation.rs` and `reader/findings.rs`.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use contracts::BlobError;
use sc_config::Secret;
use sc_testdb::TestDb;
use sunnycloud_blobstore::{BlobstoreConfig, FileBlobReader, MasterKeyring};

use crate::security::kit::{Read, read_all, store};
use crate::security::support::{MIB, Rig};

const OTHER: [u8; 32] = [0x44; 32];

fn key_file(rig: &Rig, name: &str, key: &[u8; 32]) -> PathBuf {
    let path = rig._scratch.0.join(name);
    fs::write(&path, key).expect("key file");
    path
}

fn with_key(config: &BlobstoreConfig, file: &std::path::Path) -> BlobstoreConfig {
    BlobstoreConfig {
        master_key_file: Secret::new(file.to_string_lossy().into_owned()),
        ..config.clone()
    }
}

fn reader(rig: &Rig, keyring: Arc<MasterKeyring>) -> FileBlobReader {
    FileBlobReader::new(
        &rig.config,
        keyring,
        rig.api.clone(),
        rig.audit.clone(),
        rig.clock.clone(),
    )
    .expect("reader")
}

fn assert_no_plaintext(read: &Read, what: &str) {
    assert!(
        matches!(read.open, Some(BlobError::KeyUnavailable)),
        "{what}: {read:?}"
    );
    assert!(read.bytes.is_empty(), "{what}: plaintext returned");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blob_wrapped_under_key_a_opened_while_only_key_b_is_loaded_returns_no_byte() {
    // Arrange
    let rig = Rig::new().await;
    let blob = store(&rig, rig.account, &vec![8; 2 * MIB + 5]).await;
    let other_db = TestDb::clone_template().await;
    let other_api = other_db.api().await;
    let other_volume = rig._scratch.0.join("volume-b");
    fs::create_dir_all(&other_volume).expect("volume b");
    let other = key_file(&rig, "b.key", &OTHER);
    let config_b = BlobstoreConfig {
        blob_root: Some(other_volume.to_string_lossy().into_owned()),
        ..with_key(&rig.config, &other)
    };
    let audit_b = sc_audit::AuditWriter::new(other_api.clone(), rig.clock.clone());
    let keyring_b = Arc::new(MasterKeyring::new(config_b, other_api.clone(), audit_b));
    keyring_b
        .load_and_verify()
        .await
        .expect("key B starts on its own empty volume");

    // Act
    let read = read_all(&reader(&rig, Arc::clone(&keyring_b)), blob.blob_id, &blob).await;

    // Assert
    assert_eq!(blob.master_key_id, 1);
    assert_no_plaintext(&read, "key B as id 1");
    drop((keyring_b, other_api));
    assert_eq!(other_db.finish().await, 0, "connections left open");
    rig.finish().await;
}
