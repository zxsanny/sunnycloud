//! `KeyringTransfer` (ADR-019 D11, D19, D20): the main server seals its loaded ring, its key check file and the
//! caller's bytes to a data server's public key, bound to the data server id and the bundle version; the data server
//! installs the ring into its key folder, anchored by its own key check file, and reloads its running ring from it.

use contracts::{
    InstalledRing, KeyError, KeyTransferError, RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret,
    SealContext, SealedRing, async_trait,
};
use sc_observability::{log_error, log_info, log_warn};
use zeroize::Zeroizing;

use super::keycheck::KeyCheck;
use super::ring::KeyRing;
use super::{MasterKeyring, compare_with_ring, key_folder, sealed, volume};
use crate::error::{BlobIds, event_fault, transfer_error_from_io, transfer_error_from_key};

impl MasterKeyring {
    /// A new data server key pair: the 32-byte X-Wing seed and its public key. Stateless.
    pub fn new_recipient(
        &self,
    ) -> Result<(RecipientSecret, [u8; RECIPIENT_PUBLIC_KEY_LEN]), KeyTransferError> {
        sealed::new_recipient()
    }

    /// Whether the KEM accepts `public` as a public key. Stateless.
    pub fn check_recipient(&self, public: &[u8; RECIPIENT_PUBLIC_KEY_LEN]) -> bool {
        sealed::check_recipient(public)
    }

    /// Main server: the ring loaded by [`MasterKeyring::load_and_verify`], the volume's `.keycheck` and `extra`,
    /// sealed to `recipient` and bound to `context`. No loaded ring, no key check file, or a public key the KEM
    /// refuses is `Unexpected`.
    pub async fn seal_ring(
        &self,
        recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
        context: &SealContext,
        extra: &[u8],
    ) -> Result<SealedRing, KeyTransferError> {
        let ring = self
            .loaded()
            .ok_or_else(|| unexpected("key ring not loaded"))?;
        let root = self.volume_root().await.map_err(transfer_error_from_key)?;
        let check = volume::read_key_check(&root)
            .await
            .map_err(transfer_error_from_key)?
            .ok_or_else(|| unexpected("key check file absent"))?;
        sealed::seal(&ring, &check, extra, recipient, context)
    }

    /// Data server ([`MasterKeyring::with_key_folder`]): opens `sealed` for `context` (another data server id or
    /// version is `Rejected`), checks every key id the volume's `.keycheck` already holds (another key under a known
    /// id, or a ring sharing no id with it, is `KeyCheckMismatch`), then writes the new ids' key files, the key check
    /// (the commit point) and the current id. Known ids are never rewritten and no id is removed; a known id whose
    /// key file is gone (the key check vouches for it, so the start would refuse) gets its file back from the
    /// verified ring. Without a key check yet (the first install) every id is new. Any refusal writes nothing.
    ///
    /// Then the running ring is reloaded from the committed folder with the start's loader and comparison and
    /// swapped in (D20), also on a data server that held no ring yet; the ids returned are the ones now loaded. A
    /// reload failure keeps the ring that was loaded and is `Unexpected`; the committed files stay on disk.
    pub async fn install_sealed_ring(
        &self,
        sealed: &SealedRing,
        recipient: &RecipientSecret,
        context: &SealContext,
    ) -> Result<InstalledRing, KeyTransferError> {
        let folder = self
            .key_folder
            .as_deref()
            .ok_or_else(|| unexpected("no key folder on this server"))?;
        let _one_install = self.install_lock.lock().await;
        let opened = sealed::open(sealed, recipient, context).inspect_err(|_| {
            log_warn!("sealed key ring rejected");
        })?;
        let root = self.volume_root().await.map_err(transfer_error_from_key)?;
        let held = volume::read_key_check(&root)
            .await
            .map_err(transfer_error_from_key)?;
        let new_ids: Vec<i16> = match &held {
            Some(check) => compare_with_ring(check, &opened.ring)
                .map_err(|error| {
                    log_warn!("sealed key ring does not match the key check");
                    transfer_error_from_key(error)
                })?
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
            None => opened.ring.iter().map(|(id, _)| id).collect(),
        };
        let mut check = held.unwrap_or_default();
        let lost_ids = lost_known_ids(folder, &check, &opened.ring).await?;
        let mut files = Vec::with_capacity(new_ids.len() + lost_ids.len());
        for id in new_ids.iter().chain(&lost_ids) {
            let secret = opened
                .ring
                .get(*id)
                .ok_or_else(|| unexpected("ring id without key"))?;
            files.push((*id, Zeroizing::new(*secret.as_bytes())));
        }
        for id in &new_ids {
            let secret = opened
                .ring
                .get(*id)
                .ok_or_else(|| unexpected("ring id without key"))?;
            check.seal(*id, secret).map_err(transfer_error_from_key)?;
        }
        // Also creates the folder, so `current` can be written even when no key file is.
        key_folder::write_keys(folder, files)
            .await
            .map_err(|error| transfer_error_from_io(&error))?;
        if !new_ids.is_empty() {
            volume::write_key_check(&root, &check)
                .await
                .map_err(transfer_error_from_key)?;
        }
        let current = opened.ring.view().current_key_id;
        let held_current = key_folder::read_current(folder)
            .await
            .map_err(transfer_error_from_key)?;
        if held_current != Some(current) {
            key_folder::write_current(folder, current)
                .await
                .map_err(|error| transfer_error_from_io(&error))?;
        }
        log_info!("sealed key ring installed");
        let reloaded = self.load_committed(folder).await.map_err(|error| {
            log_error!("key ring reload after the install failed", err = &error);
            unexpected("key ring reload failed")
        })?;
        let keyring = self
            .replace_ring(reloaded)
            .map_err(transfer_error_from_key)?;
        log_info!("installed key ring loaded");
        Ok(InstalledRing {
            keyring,
            extra: opened.extra,
        })
    }
}

#[async_trait]
impl contracts::KeyringTransfer for MasterKeyring {
    fn new_recipient(
        &self,
    ) -> Result<(RecipientSecret, [u8; RECIPIENT_PUBLIC_KEY_LEN]), KeyTransferError> {
        MasterKeyring::new_recipient(self)
    }

    fn check_recipient(&self, public: &[u8; RECIPIENT_PUBLIC_KEY_LEN]) -> bool {
        MasterKeyring::check_recipient(self, public)
    }

    fn loaded_ring(&self) -> Option<contracts::Keyring> {
        self.loaded().map(|ring| ring.view())
    }

    async fn seal_ring(
        &self,
        recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
        context: &SealContext,
        extra: &[u8],
    ) -> Result<SealedRing, KeyTransferError> {
        MasterKeyring::seal_ring(self, recipient, context, extra).await
    }

    async fn install_sealed_ring(
        &self,
        sealed: &SealedRing,
        recipient: &RecipientSecret,
        context: &SealContext,
    ) -> Result<InstalledRing, KeyTransferError> {
        MasterKeyring::install_sealed_ring(self, sealed, recipient, context).await
    }
}

/// Ids the key check holds and the verified ring carries whose key file is missing from `folder` (a folder that
/// does not exist holds none).
async fn lost_known_ids(
    folder: &std::path::Path,
    check: &KeyCheck,
    ring: &KeyRing,
) -> Result<Vec<i16>, KeyTransferError> {
    let present = match key_folder::committed_key_paths(folder, check).await {
        Ok(paths) => paths,
        Err(KeyError::FileMissing) => std::collections::BTreeMap::new(),
        Err(error) => return Err(transfer_error_from_key(error)),
    };
    Ok(check
        .ids()
        .filter(|id| !present.contains_key(id) && ring.get(*id).is_some())
        .collect())
}

fn unexpected(what: &'static str) -> KeyTransferError {
    KeyTransferError::Unexpected(event_fault(what, BlobIds::default()))
}
