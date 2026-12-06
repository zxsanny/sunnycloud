//! `KeyringTransfer` (ADR-019 D11): the main server seals its loaded ring and key check file to a data server's
//! public key; the data server installs a sealed ring into its key folder, anchored by its own key check file.

use contracts::{
    KeyTransferError, Keyring, RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret, SealedRing, async_trait,
};
use sc_observability::{log_info, log_warn};
use zeroize::Zeroizing;

use super::keycheck::KeyCheck;
use super::{MasterKeyring, compare_with_ring, key_folder, sealed, volume};
use crate::error::{BlobIds, event_fault, transfer_error_from_io, transfer_error_from_key};

impl MasterKeyring {
    /// Main server: the ring loaded by [`MasterKeyring::load_and_verify`] and the volume's `.keycheck`, sealed to
    /// `recipient`. No loaded ring, no key check file, or a public key the KEM refuses is `Unexpected`.
    pub async fn seal_ring(
        &self,
        recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
    ) -> Result<SealedRing, KeyTransferError> {
        let ring = self
            .ring
            .get()
            .ok_or_else(|| unexpected("key ring not loaded"))?;
        let root = self.volume_root().await.map_err(transfer_error_from_key)?;
        let check = volume::read_key_check(&root)
            .await
            .map_err(transfer_error_from_key)?
            .ok_or_else(|| unexpected("key check file absent"))?;
        sealed::seal(ring, &check, recipient)
    }

    /// Data server ([`MasterKeyring::with_key_folder`]): opens `sealed`, checks every key id the volume's
    /// `.keycheck` already holds (another key under a known id, or a ring sharing no id with it, is
    /// `KeyCheckMismatch`), then writes the new ids' key files, the key check (the commit point) and the current
    /// id. Known ids are never rewritten and no id is removed. Without a key check yet (the first install) every
    /// id is new. Any refusal writes nothing. The loaded ring does not change: the new keys load at the next start.
    pub async fn install_sealed_ring(
        &self,
        sealed: &SealedRing,
        recipient: &RecipientSecret,
    ) -> Result<Keyring, KeyTransferError> {
        let folder = self
            .key_folder
            .as_deref()
            .ok_or_else(|| unexpected("no key folder on this server"))?;
        let _one_install = self.install_lock.lock().await;
        let opened = sealed::open(sealed, recipient).inspect_err(|_| {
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
        if !new_ids.is_empty() {
            let mut files = Vec::with_capacity(new_ids.len());
            for id in &new_ids {
                let secret = opened
                    .ring
                    .get(*id)
                    .ok_or_else(|| unexpected("ring id without key"))?;
                check.seal(*id, secret).map_err(transfer_error_from_key)?;
                files.push((*id, Zeroizing::new(*secret.as_bytes())));
            }
            key_folder::write_keys(folder, files)
                .await
                .map_err(|error| transfer_error_from_io(&error))?;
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
        Ok(held_view(&check, current))
    }
}

#[async_trait]
impl contracts::KeyringTransfer for MasterKeyring {
    async fn seal_ring(
        &self,
        recipient: &[u8; RECIPIENT_PUBLIC_KEY_LEN],
    ) -> Result<SealedRing, KeyTransferError> {
        MasterKeyring::seal_ring(self, recipient).await
    }

    async fn install_sealed_ring(
        &self,
        sealed: &SealedRing,
        recipient: &RecipientSecret,
    ) -> Result<Keyring, KeyTransferError> {
        MasterKeyring::install_sealed_ring(self, sealed, recipient).await
    }
}

fn held_view(check: &KeyCheck, current: i16) -> Keyring {
    Keyring {
        current_key_id: current,
        key_ids: check.ids().collect(),
    }
}

fn unexpected(what: &'static str) -> KeyTransferError {
    KeyTransferError::Unexpected(event_fault(what, BlobIds::default()))
}
