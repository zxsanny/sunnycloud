//! The exports for Kotlin and Swift through UniFFI (`vault_core_api.md`, UniFFI form). Random bytes come from the
//! system inside this library, so no key is ever made of bytes that passed through the app. Every call blocks: the app
//! calls from a background thread.

use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

use zeroize::Zeroizing;

use crate::session::{FileStream, Session};
use crate::{EntryKind, FileId, KdfParams, KnownVault, OsRandom, Platform, VaultError};

const PLATFORM: Platform = Platform::WebOrMobile;

/// An open vault. After [`lock`](Self::lock) every call on it and on its files is `Closed`.
#[derive(uniffi::Object)]
pub struct OpenVault(Session);

#[derive(uniffi::Record)]
pub struct CreatedVault {
    /// What the server stores.
    pub header_bytes: Vec<u8>,
    /// Shown once; nothing keeps it.
    pub recovery_key: String,
    pub vault: Arc<OpenVault>,
}

#[derive(uniffi::Record)]
pub struct ChangedHeader {
    pub header_bytes: Vec<u8>,
    /// What the device remembers once the server has accepted the header.
    pub known: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct EntryName {
    pub name: String,
    /// `None` for a folder.
    pub file_id: Option<Arc<FileId>>,
    pub server_suffix: String,
}

fn known(record: Option<Vec<u8>>) -> Result<Option<KnownVault>, VaultError> {
    record
        .map(|bytes| KnownVault::from_bytes(&bytes))
        .transpose()
}

fn opened(vault: crate::UnlockedVault) -> Arc<OpenVault> {
    Arc::new(OpenVault(Session::new(vault)))
}

#[uniffi::export]
pub fn check_passphrase(passphrase: String) -> Result<(), VaultError> {
    crate::check_passphrase(&Zeroizing::new(passphrase))
}

#[uniffi::export]
pub fn generate_passphrase() -> Result<String, VaultError> {
    crate::generate_passphrase(&mut OsRandom)
}

#[uniffi::export]
pub fn create_vault(passphrase: String, name: String) -> Result<CreatedVault, VaultError> {
    let passphrase = Zeroizing::new(passphrase);
    let new = crate::create_vault(&passphrase, &name, KdfParams::default(), &mut OsRandom)?;
    Ok(CreatedVault {
        header_bytes: new.header_bytes,
        recovery_key: new.recovery_key.to_string(),
        vault: opened(new.vault),
    })
}

/// `known` is what this device remembers of the vault; `None` only when it has never opened it.
#[uniffi::export]
pub fn unlock(
    header_bytes: Vec<u8>,
    passphrase: String,
    known: Option<Vec<u8>>,
) -> Result<Arc<OpenVault>, VaultError> {
    let passphrase = Zeroizing::new(passphrase);
    let known = self::known(known)?;
    crate::unlock(&header_bytes, &passphrase, known.as_ref(), PLATFORM).map(opened)
}

#[uniffi::export]
pub fn unlock_with_recovery(
    header_bytes: Vec<u8>,
    recovery_key: String,
    known: Option<Vec<u8>>,
) -> Result<Arc<OpenVault>, VaultError> {
    let recovery_key = Zeroizing::new(recovery_key);
    let known = self::known(known)?;
    crate::unlock_with_recovery(&header_bytes, &recovery_key, known.as_ref(), PLATFORM).map(opened)
}

/// The id of a file that is added to the vault; an existing file has its id in its name.
#[uniffi::export]
pub fn new_file_id() -> Result<Arc<FileId>, VaultError> {
    FileId::new(&mut OsRandom).map(Arc::new)
}

#[uniffi::export]
impl OpenVault {
    pub fn name(&self) -> Result<String, VaultError> {
        self.0.with(|vault| Ok(vault.name().to_string()))
    }

    /// What the device remembers of this vault, for the next `unlock`.
    pub fn known(&self) -> Result<Vec<u8>, VaultError> {
        self.0.with(|vault| Ok(vault.known().to_bytes().to_vec()))
    }

    /// Changes the passphrase; `header_bytes` is the newest header, as the server has it.
    pub fn rewrap_header(
        &self,
        header_bytes: Vec<u8>,
        new_passphrase: String,
        known: Option<Vec<u8>>,
    ) -> Result<ChangedHeader, VaultError> {
        let new_passphrase = Zeroizing::new(new_passphrase);
        let known = self::known(known)?;
        let changed = self.0.with(|vault| {
            crate::rewrap_header(
                vault,
                &header_bytes,
                &new_passphrase,
                KdfParams::default(),
                known.as_ref(),
                &mut OsRandom,
            )
        })?;
        Ok(ChangedHeader {
            header_bytes: changed.header_bytes,
            known: changed.known.to_bytes().to_vec(),
        })
    }

    /// Starts a new revision of a file; `envelope()` of the stream goes into its `client_meta`.
    pub fn begin_encrypt(
        &self,
        file_id: Arc<FileId>,
        plaintext_len: u64,
        max_file_bytes: u64,
    ) -> Result<Arc<FileStream>, VaultError> {
        self.0
            .begin_encrypt(&file_id, plaintext_len, max_file_bytes, &mut OsRandom)
            .map(Arc::new)
    }

    /// `file_id` comes from the file's name, `envelope` from `client_meta` of the revision.
    pub fn begin_decrypt(
        &self,
        file_id: Arc<FileId>,
        envelope: String,
    ) -> Result<Arc<FileStream>, VaultError> {
        self.0.begin_decrypt(&file_id, envelope).map(Arc::new)
    }

    pub fn seal_file_name(&self, name: String, file_id: Arc<FileId>) -> Result<String, VaultError> {
        self.0
            .with(|vault| crate::seal_name(vault, &name, Some(&file_id), &mut OsRandom))
    }

    pub fn seal_folder_name(&self, name: String) -> Result<String, VaultError> {
        self.0
            .with(|vault| crate::seal_name(vault, &name, None, &mut OsRandom))
    }

    pub fn open_name(&self, listed: String, kind: EntryKind) -> Result<EntryName, VaultError> {
        let opened = self
            .0
            .with(|vault| crate::open_name(vault, &listed, kind))?;
        Ok(EntryName {
            name: opened.name.to_string(),
            file_id: opened.file_id.map(Arc::new),
            server_suffix: opened.server_suffix,
        })
    }

    /// Wipes every key of this vault and of its open files.
    pub fn lock(&self) {
        self.0.lock();
    }
}
