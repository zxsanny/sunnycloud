//! Finding, making and opening a vault. One is open at a time (ADR-024).

use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use tracing::warn;
use uuid::Uuid;
use vault_core::{KdfParams, KnownVault, OsRandom, Platform, Session, UnlockedVault, VaultError};
use zeroize::Zeroizing;

use crate::error::{PhoneVaultError, of_opening, of_storage};
use crate::known::RecordPlace;
use crate::phone_vault::{Opened, PhoneVault, blocking};
use crate::server::{AccountKey, ListedVault, VaultServer};

const PLATFORM: Platform = Platform::WebOrMobile;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum VaultState {
    /// No vault is open. `vaults` are those the person can open: their own, oldest first, then those that others share
    /// with them. A file in a new vault can have up to `max_file_bytes`.
    Closed {
        vaults: Vec<ListedVault>,
        max_file_bytes: u64,
    },
    Open {
        vault: ListedVault,
    },
}

/// What opens a vault.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    Passphrase,
    RecoveryKey,
}

/// A header that is not the one this phone knows, and the person's word on it, which counts for that very header only.
#[derive(Default)]
pub(crate) struct ChangedHeader {
    refused: Option<Vec<u8>>,
    accepted: Option<Vec<u8>>,
}

impl PhoneVault {
    /// Keeps `vault` open in place of another one. `false` when the person locked it while it was being opened: it is
    /// then wiped.
    fn keep(
        &self,
        keys: UnlockedVault,
        account: AccountKey,
        vault: ListedVault,
        max_file_bytes: u64,
        locks: u64,
    ) -> bool {
        let mut slot = self.slot();
        if self.locks.load(Ordering::Acquire) != locks {
            return false;
        }
        let before = slot.replace(Arc::new(Opened {
            account,
            session: Session::new(keys),
            vault,
            max_file_bytes,
        }));
        if let Some(before) = before {
            before.session.lock();
        }
        true
    }

    fn place_of(&self, server: &dyn VaultServer, vault: Uuid, shared: bool) -> RecordPlace {
        RecordPlace::new(&self.directory, server.account(), vault, shared)
    }

    async fn open_with(
        &self,
        vault: ListedVault,
        secret: String,
        by: By,
    ) -> Result<(), PhoneVaultError> {
        let secret = Zeroizing::new(secret);
        let locks = self.locks.load(Ordering::Acquire);
        let _turn = self.opening.lock().await;
        let server = self.accounts.server().await?;
        let max_file_bytes = server.max_file_bytes().await?;
        let offered = server.header(&vault).await.map_err(|error| match error {
            PhoneVaultError::NotFound => PhoneVaultError::NoVault,
            other => other,
        })?;
        // The person chose their own vault by its id, so the answer cannot give it another one. A share has its own id.
        let place = match vault.share() {
            Some(_) => self.place_of(&*server, offered.vault, true),
            None => self.place_of(&*server, vault.id, false),
        };
        let before = place.read(&offered.bytes);
        let before = before.map_err(|error| of_storage(&error))?;
        let known = match self.is_accepted(&offered.bytes) {
            true => None,
            false => before.record.clone(),
        };
        let header = offered.bytes.clone();
        let opened = blocking(move || {
            let known = known.as_deref().map(KnownVault::from_bytes).transpose()?;
            match by {
                By::Passphrase => vault_core::unlock(&header, &secret, known.as_ref(), PLATFORM),
                By::RecoveryKey => {
                    vault_core::unlock_with_recovery(&header, &secret, known.as_ref(), PLATFORM)
                }
            }
        })
        .await?;
        let keys = match opened {
            Ok(keys) => keys,
            Err(VaultError::WrongPassphraseOrTampered) => {
                // It changes nothing for the person whether the server heard of it.
                if let Err(error) = server.report_unlock_failure(&vault).await {
                    warn!(%error, "a wrong passphrase could not be reported");
                }
                return Err(match by {
                    By::Passphrase => PhoneVaultError::WrongPassphrase,
                    By::RecoveryKey => PhoneVaultError::WrongRecoveryKey,
                });
            }
            Err(error) => {
                let error = of_opening(error);
                if error == PhoneVaultError::NotTheKnownVault {
                    self.changed_header().refused = Some(offered.bytes);
                }
                return Err(error);
            }
        };
        let stored = place.store(&keys.known().to_bytes(), &before);
        stored.map_err(|error| of_storage(&error))?;
        // The word was for one opening; from here on the new record decides.
        *self.changed_header() = ChangedHeader::default();
        let account = server.account().clone();
        if !self.keep(keys, account, vault, max_file_bytes, locks) {
            return Err(PhoneVaultError::Locked);
        }
        Ok(())
    }

    fn changed_header(&self) -> std::sync::MutexGuard<'_, ChangedHeader> {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_accepted(&self, header: &[u8]) -> bool {
        self.changed_header().accepted.as_deref() == Some(header)
    }
}

#[cfg_attr(feature = "uniffi", uniffi::export(async_runtime = "tokio"))]
impl PhoneVault {
    pub async fn state(&self) -> Result<VaultState, PhoneVaultError> {
        match self.opened().await {
            Ok((opened, _)) => {
                let vault = opened.vault.clone();
                return Ok(VaultState::Open { vault });
            }
            Err(PhoneVaultError::Locked) => {}
            Err(error) => return Err(error),
        }
        let server = self.accounts.server().await?;
        let vaults = server.vaults().await?;
        let max_file_bytes = server.max_file_bytes().await?;
        // One may have been opened while the server answered.
        if let Some(opened) = &*self.slot() {
            let vault = opened.vault.clone();
            return Ok(VaultState::Open { vault });
        }
        Ok(VaultState::Closed {
            vaults,
            max_file_bytes,
        })
    }

    /// Makes a vault, whatever others the account has, and leaves it open, unless it was locked meanwhile. The answer is
    /// the recovery key: it is shown once and kept nowhere. `NameTaken` when the person's files have a folder `name`.
    pub async fn create(
        &self,
        passphrase: String,
        name: String,
    ) -> Result<String, PhoneVaultError> {
        let passphrase = Zeroizing::new(passphrase);
        let locks = self.locks.load(Ordering::Acquire);
        let _turn = self.opening.lock().await;
        let server = self.accounts.server().await?;
        let max_file_bytes = server.max_file_bytes().await?;
        // The vault's own folder stands among the ordinary files, so its name is checked by the server.
        let folder_name = name.clone();
        let made = blocking({
            let name = name.clone();
            move || {
                vault_core::create_vault(&passphrase, &name, KdfParams::default(), &mut OsRandom)
            }
        });
        let made = made.await?.map_err(of_opening)?;

        let account = server.account().clone();
        let root = server.create_folder(account.root, folder_name).await?;
        let mut stored = server.create_vault(root, made.header_bytes).await;
        if stored == Err(PhoneVaultError::ServerUnreachable) {
            // Only the answer may be lost. The vault is then there, and nobody has seen its recovery key yet.
            let vaults = server.vaults().await?;
            if let Some(vault) = vaults.iter().find(|vault| vault.root == root) {
                stored = Ok(vault.id);
            }
        }
        let id = match stored {
            Ok(id) => id,
            Err(error) => {
                if let Err(left) = server.delete(root, None).await {
                    warn!(error = %left, "the folder of a vault that was not made is left");
                }
                return Err(error);
            }
        };
        // The vault is there, and only this answer has its recovery key: nothing may fail from here on. A record that
        // was not written is written when the vault is opened next, and a vault locked meanwhile stays locked.
        let place = self.place_of(&*server, id, false);
        if let Err(error) = place.write_new(&made.vault.known().to_bytes()) {
            warn!(%error, "the new vault could not be remembered");
        }
        let vault = ListedVault {
            id,
            root,
            name,
            shared_by: None,
            read_only: false,
            in_trash: false,
        };
        self.keep(made.vault, account, vault, max_file_bytes, locks);
        Ok(made.recovery_key.to_string())
    }

    /// Opens one of the vaults that `state` listed. A wrong passphrase opens nothing and is reported to the server,
    /// without what was typed.
    pub async fn unlock(
        &self,
        vault: ListedVault,
        passphrase: String,
    ) -> Result<(), PhoneVaultError> {
        self.open_with(vault, passphrase, By::Passphrase).await
    }

    pub async fn unlock_with_recovery(
        &self,
        vault: ListedVault,
        recovery_key: String,
    ) -> Result<(), PhoneVaultError> {
        self.open_with(vault, recovery_key, By::RecoveryKey).await
    }

    /// After `NotTheKnownVault`, when the person says that the vault is a new one or that the server was restored from a
    /// backup: the next `unlock` takes the header that was refused, and no other. What the phone remembers gives way
    /// only when that header has opened.
    pub fn forget_known_vault(&self) {
        let mut changed = self.changed_header();
        changed.accepted = changed.refused.take();
    }
}
