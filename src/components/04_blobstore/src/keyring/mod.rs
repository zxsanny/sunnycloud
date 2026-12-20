//! The master keyring: the keys of the installation, the key check that stops a wrong key before anything is
//! served, and the wrap of per-blob data keys (XChaCha20-Poly1305, AAD = blob id, one AEAD call per request and
//! no key cache).
//!
//! The inherent methods have the signatures of the `MasterKeyring` port of `contracts`, which this type
//! implements by calling them. `rewrap_batch` is in its own module, the read-only key check of `doctor` in
//! another, `KeyringTransfer` (seal on the main server, install on a data server) in `transfer`.
//!
//! The loaded ring is shared and swappable (D20): readers take a reference to the ring loaded at that moment and
//! release the lock at once; an install on a data server replaces it with the ring its key folder now commits.

mod doctor;
mod key_folder;
mod keycheck;
mod keyring_repo;
mod rewrap;
mod ring;
mod sealed;
mod sealer;
mod secret;
mod transfer;
mod volume;

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use contracts::{BlobError, KeyError, Keyring, MasterKey, async_trait};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter};
use sc_db::Db;
use sc_observability::{log_error, log_info};
use uuid::Uuid;

use crate::config::{BlobstoreConfig, FILE_KEY_ID};
use crate::data_key::{DATA_KEY_LEN, DataKey};
use crate::error::{
    BlobIds, blob_error_from_io, blob_error_from_unwrap, event_fault, key_error_from_audit,
    key_error_from_cipher, key_error_from_volume,
};
use keycheck::KeyCheck;
use ring::KeyRing;
use secret::MasterSecret;

pub use doctor::KeyDoctorCheck;

const SAMPLE_SIZE: i64 = 100;

pub struct MasterKeyring {
    config: BlobstoreConfig,
    db: Db,
    audit: AuditWriter,
    /// `None` until a load succeeds. A poisoned lock reads as `None`: no key is served.
    ring: RwLock<Option<Arc<KeyRing>>>,
    /// A data server's key folder: the ring is loaded from it and a sealed ring is installed into it.
    key_folder: Option<PathBuf>,
    install_lock: tokio::sync::Mutex<()>,
}

impl MasterKeyring {
    /// Holds no key until [`MasterKeyring::load_and_verify`] succeeds.
    pub fn new(config: BlobstoreConfig, db: Db, audit: AuditWriter) -> Self {
        MasterKeyring {
            config,
            db,
            audit,
            ring: RwLock::new(None),
            key_folder: None,
            install_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// A data server's keyring: the ring is the key files of `key_folder` that the volume's `.keycheck` holds, so
    /// `master_key_file`, `master_key_ring` and `master_key_current` are not read; a sealed ring is installed there.
    pub fn with_key_folder(
        config: BlobstoreConfig,
        key_folder: PathBuf,
        db: Db,
        audit: AuditWriter,
    ) -> Self {
        MasterKeyring {
            key_folder: Some(key_folder),
            ..MasterKeyring::new(config, db, audit)
        }
    }

    /// Reads the key files and checks each key against `.keycheck`. On a start without the file the check is
    /// created only when the `blobs` table and the volume are both empty. A ring id the file does not know yet is
    /// added when at least one other ring key verified (a rotation). Any error leaves the keyring empty, so no
    /// data key can be wrapped or unwrapped. A loaded keyring is returned as it is. With a key folder the ring is
    /// what the key check commits there ([`MasterKeyring::with_key_folder`]), and an install replaces it in place.
    pub async fn load_and_verify(&self) -> Result<Keyring, KeyError> {
        if let Some(ring) = self.loaded() {
            return Ok(ring.view());
        }
        let (ring, root, check) = match &self.key_folder {
            None => {
                let ring = KeyRing::load(&self.config).await?;
                let root = self.volume_root().await?;
                let check = volume::read_key_check(&root).await?;
                (ring, root, check)
            }
            Some(folder) => {
                let root = self.volume_root().await?;
                let check = volume::read_key_check(&root).await?;
                (
                    KeyRing::load_folder(folder, check.as_ref()).await?,
                    root,
                    check,
                )
            }
        };
        match check {
            Some(check) => update_key_check(&root, check, &ring).await?,
            None => create_key_check(&self.db, &root, &ring).await?,
        }
        log_info!("startup key check passed");
        // A ring an install swapped in meanwhile is newer than this one, so the first ring stored is kept.
        let mut slot = self.ring.write().map_err(|_| ring_lock_poisoned())?;
        Ok(slot.get_or_insert_with(|| Arc::new(ring)).view())
    }

    /// The ring loaded at this moment; `None` before a load succeeded or when the lock is poisoned.
    fn loaded(&self) -> Option<Arc<KeyRing>> {
        match self.ring.read() {
            Ok(slot) => slot.clone(),
            Err(_) => {
                log_error!("key ring lock poisoned, no key is served");
                None
            }
        }
    }

    /// Swaps `ring` in for the loaded one and returns its view.
    fn replace_ring(&self, ring: KeyRing) -> Result<Keyring, KeyError> {
        let view = ring.view();
        let mut slot = self.ring.write().map_err(|_| ring_lock_poisoned())?;
        *slot = Some(Arc::new(ring));
        Ok(view)
    }

    /// A data server's ring as `folder` and the volume's `.keycheck` commit it, with the comparison of the start and
    /// nothing written: no key check, or a committed id without its key file, is `FileMissing`; a key file whose
    /// key does not match the key check is `KeyCheckMismatch`.
    async fn load_committed(&self, folder: &Path) -> Result<KeyRing, KeyError> {
        let root = self.volume_root().await?;
        let check = volume::read_key_check(&root)
            .await?
            .ok_or(KeyError::FileMissing)?;
        let ring = KeyRing::load_folder(folder, Some(&check)).await?;
        // `load_folder` loads only ids the key check holds, so no id is left unknown.
        compare_with_ring(&check, &ring)?;
        Ok(ring)
    }

    /// For a restored volume without `.keycheck`: the candidate must unwrap a random sample of up to 100
    /// committed blobs before the file is written, and an empty `blobs` table skips the sample. The candidate is
    /// key 1. A failed sample writes nothing. The success is audited as `admin_action` before the file is written.
    /// With a `.keycheck` present the candidate is only compared with it.
    pub async fn init_key_check(&self, candidate: &MasterKey) -> Result<(), KeyError> {
        let secret = MasterSecret::from_slice(&candidate.0)?;
        let root = self.volume_root().await?;
        if let Some(existing) = volume::read_key_check(&root).await? {
            return match existing.verify(FILE_KEY_ID, &secret) {
                Some(true) => Ok(()),
                _ => Err(KeyError::KeyCheckMismatch),
            };
        }
        let sample = keyring_repo::sample_committed(&self.db, SAMPLE_SIZE).await?;
        for (blob_id, wrapped) in &sample {
            if let Err(error) = secret.open(blob_id.as_bytes(), wrapped) {
                let cause = key_error_from_cipher(error, blob_ids(*blob_id));
                log_error!("key check sample failed", err = &cause);
                return Err(KeyError::KeyCheckSampleFailed { blob_id: *blob_id });
            }
        }
        let mut check = KeyCheck::default();
        check.seal(FILE_KEY_ID, &secret)?;
        let event = AuditEvent {
            detail: AuditDetail::new()
                .with_code("action", "keycheck_init")
                .with_int("sampled", i64::try_from(sample.len()).unwrap_or(i64::MAX)),
            ..AuditEvent::new(AuditEventKind::AdminAction)
        };
        self.audit
            .record(event)
            .await
            .map_err(key_error_from_audit)?;
        volume::write_key_check(&root, &check).await
    }

    /// Wraps `key` under the current key id; returns the bytes for `blobs.wrapped_key` and that id.
    pub fn wrap_data_key(&self, blob_id: Uuid, key: &DataKey) -> Result<(Vec<u8>, i16), BlobError> {
        let ring = self.loaded().ok_or(BlobError::KeyUnavailable)?;
        let (id, secret) = ring.current().ok_or(BlobError::KeyUnavailable)?;
        let wrapped = secret
            .seal(blob_id.as_bytes(), key.as_bytes())
            .map_err(|_| {
                blob_error_from_io(std::io::Error::other("cipher failure"), blob_ids(blob_id))
            })?;
        Ok((wrapped, id))
    }

    /// Whether the loaded ring holds master key `id`; false before [`MasterKeyring::load_and_verify`] succeeded.
    pub(crate) fn holds_key(&self, id: i16) -> bool {
        self.loaded().is_some_and(|ring| ring.get(id).is_some())
    }

    /// One AEAD call. A key id the ring does not hold, a wrap made for another blob or under another key, and
    /// damaged bytes are all `KeyUnavailable`; no data key is produced.
    pub fn unwrap_data_key(
        &self,
        blob_id: Uuid,
        wrapped_key: &[u8],
        master_key_id: i16,
    ) -> Result<DataKey, BlobError> {
        let ring = self.loaded();
        let Some(secret) = ring.as_deref().and_then(|ring| ring.get(master_key_id)) else {
            log_error!("data key unwrap refused: master key id not held");
            return Err(BlobError::KeyUnavailable);
        };
        let plaintext = secret
            .open(blob_id.as_bytes(), wrapped_key)
            .map_err(|error| {
                let cause = key_error_from_cipher(error, blob_ids(blob_id));
                log_error!("data key unwrap failed", err = &cause);
                blob_error_from_unwrap(error)
            })?;
        let bytes: &[u8; DATA_KEY_LEN] = plaintext.as_slice().try_into().map_err(|_| {
            log_error!("unwrapped data key has the wrong length");
            BlobError::KeyUnavailable
        })?;
        Ok(DataKey::from_bytes(bytes))
    }

    async fn volume_root(&self) -> Result<PathBuf, KeyError> {
        volume_root(&self.config).await
    }
}

#[async_trait]
impl contracts::MasterKeyring for MasterKeyring {
    async fn load_and_verify(&self) -> Result<Keyring, KeyError> {
        MasterKeyring::load_and_verify(self).await
    }

    async fn init_key_check(&self, candidate: &MasterKey) -> Result<(), KeyError> {
        MasterKeyring::init_key_check(self, candidate).await
    }

    async fn rewrap_batch(&self, from_id: i16, to_id: i16, n: u32) -> Result<u64, KeyError> {
        MasterKeyring::rewrap_batch(self, from_id, to_id, n).await
    }
}

async fn volume_root(config: &BlobstoreConfig) -> Result<PathBuf, KeyError> {
    match config.blob_root.as_deref() {
        Some(root) if !root.is_empty() => volume::existing_root(root).await,
        _ => Err(key_error_from_volume(std::io::Error::from(
            std::io::ErrorKind::InvalidInput,
        ))),
    }
}

fn ring_lock_poisoned() -> KeyError {
    KeyError::Unexpected(event_fault("key ring lock poisoned", BlobIds::default()))
}

fn blob_ids(blob_id: Uuid) -> BlobIds {
    BlobIds {
        blob_id: Some(blob_id),
        account_id: None,
    }
}

async fn create_key_check(db: &Db, root: &std::path::Path, ring: &KeyRing) -> Result<(), KeyError> {
    if volume::has_blob_files(root).await? || keyring_repo::any_blob(db).await? {
        return Err(KeyError::KeyCheckAbsentButBlobsExist);
    }
    let mut check = KeyCheck::default();
    for (id, secret) in ring.iter() {
        check.seal(id, secret)?;
    }
    volume::write_key_check(root, &check).await
}

async fn update_key_check(
    root: &std::path::Path,
    mut check: KeyCheck,
    ring: &KeyRing,
) -> Result<(), KeyError> {
    let unknown = compare_with_ring(&check, ring)?;
    if unknown.is_empty() {
        return Ok(());
    }
    for (id, secret) in unknown {
        check.seal(id, secret)?;
    }
    volume::write_key_check(root, &check).await
}

/// Checks every ring key the file knows. A key that does not match, or a ring none of whose keys the file
/// knows, is `KeyCheckMismatch`; the keys the file does not know yet are returned.
fn compare_with_ring<'a>(
    check: &KeyCheck,
    ring: &'a KeyRing,
) -> Result<Vec<(i16, &'a MasterSecret)>, KeyError> {
    let mut verified = 0_usize;
    let mut unknown = Vec::new();
    for (id, secret) in ring.iter() {
        match check.verify(id, secret) {
            Some(true) => verified += 1,
            Some(false) => return Err(KeyError::KeyCheckMismatch),
            None => unknown.push((id, secret)),
        }
    }
    if verified == 0 {
        return Err(KeyError::KeyCheckMismatch);
    }
    Ok(unknown)
}
