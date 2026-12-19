//! The exports for the vault page's Worker (`vault_core_api.md`, WASM form). This module asks nothing of the browser
//! but the clock of the passphrase check: random bytes are an argument, filled by the page from
//! `crypto.getRandomValues`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use wasm_bindgen::prelude::*;
use zeroize::{Zeroize, Zeroizing};

use crate::session::{FileStream, Session};
use crate::{EntryKind, FileId, KdfParams, KnownVault, Platform, RandomSource, VaultError};

const PLATFORM: Platform = Platform::WebOrMobile;

#[wasm_bindgen(inline_js = "export function vault_error(name, message, fields) { \
    return Object.assign(new Error(message), { name }, JSON.parse(fields)); }")]
extern "C" {
    fn vault_error(name: &str, message: &str, fields: &str) -> JsValue;
}

/// An `Error` with the name of the `VaultError` and its fields.
impl From<VaultError> for JsValue {
    fn from(error: VaultError) -> Self {
        let fields = match &error {
            VaultError::ParamsOutOfBounds { field } => format!(r#"{{"field":"{}"}}"#, field.name()),
            VaultError::HeaderRolledBack { seen, pinned } => {
                format!(r#"{{"seen":{seen},"pinned":{pinned}}}"#)
            }
            VaultError::TooLarge { limit } => format!(r#"{{"limit":{limit}}}"#),
            VaultError::ChunkAuthFailed { index } => format!(r#"{{"index":{index}}}"#),
            _ => "{}".to_string(),
        };
        vault_error(error.name(), &error.to_string(), &fields)
    }
}

/// Random bytes from the page, used once. Keys are made of them, so they are wiped here, and `wasm-bindgen` copies the
/// wiped bytes back into the page's array.
struct Given<'a> {
    bytes: &'a mut [u8],
    used: usize,
}

impl<'a> Given<'a> {
    /// Refuses an array of zeros: it was never filled, or it was used before.
    fn new(bytes: &'a mut [u8]) -> Result<Self, VaultError> {
        if bytes.iter().all(|byte| *byte == 0) {
            return Err(VaultError::Rng);
        }
        Ok(Self { bytes, used: 0 })
    }
}

impl RandomSource for Given<'_> {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        let end = self.used + dest.len();
        let next = self.bytes.get(self.used..end).ok_or(VaultError::Rng)?;
        dest.copy_from_slice(next);
        self.used = end;
        Ok(())
    }
}

impl Drop for Given<'_> {
    fn drop(&mut self) {
        self.bytes.zeroize();
    }
}

/// Random bytes that are enough for any one call.
#[wasm_bindgen]
pub fn random_len() -> u32 {
    256
}

/// An open vault. After [`lock`](Self::lock) every call on it and on its files is `Closed`.
#[wasm_bindgen]
#[derive(Clone)]
pub struct OpenVault(Session);

#[wasm_bindgen(getter_with_clone)]
pub struct CreatedVault {
    /// What the server stores.
    pub header_bytes: Vec<u8>,
    /// Shown once; nothing keeps it.
    pub recovery_key: String,
    pub vault: OpenVault,
}

#[wasm_bindgen(getter_with_clone)]
pub struct ChangedHeader {
    pub header_bytes: Vec<u8>,
    /// What the browser remembers once the server has accepted the header.
    pub known: Vec<u8>,
}

/// A header with a new recovery key; `recovery_key` is the only copy, to show once.
#[wasm_bindgen(getter_with_clone)]
pub struct RenewedRecovery {
    pub header_bytes: Vec<u8>,
    pub recovery_key: String,
    /// What the browser remembers once the server has accepted the header.
    pub known: Vec<u8>,
}

#[wasm_bindgen(getter_with_clone)]
pub struct EntryName {
    pub name: String,
    /// `undefined` for a folder.
    pub file_id: Option<FileId>,
    pub server_suffix: String,
}

fn known(record: Option<Vec<u8>>) -> Result<Option<KnownVault>, VaultError> {
    record
        .map(|bytes| KnownVault::from_bytes(&bytes))
        .transpose()
}

fn opened(vault: crate::UnlockedVault) -> OpenVault {
    OpenVault(Session::new(vault))
}

#[wasm_bindgen]
pub fn check_passphrase(passphrase: String) -> Result<(), VaultError> {
    crate::check_passphrase(&Zeroizing::new(passphrase))
}

#[wasm_bindgen]
pub fn generate_passphrase(random: &mut [u8]) -> Result<String, VaultError> {
    crate::generate_passphrase(&mut Given::new(random)?)
}

#[wasm_bindgen]
pub fn create_vault(
    passphrase: String,
    name: &str,
    random: &mut [u8],
) -> Result<CreatedVault, VaultError> {
    let passphrase = Zeroizing::new(passphrase);
    let mut random = Given::new(random)?;
    let new = crate::create_vault(&passphrase, name, KdfParams::default(), &mut random)?;
    Ok(CreatedVault {
        header_bytes: new.header_bytes,
        recovery_key: new.recovery_key.to_string(),
        vault: opened(new.vault),
    })
}

/// `known` is what this browser remembers of the vault; `undefined` only when it has never opened it.
#[wasm_bindgen]
pub fn unlock(
    header_bytes: &[u8],
    passphrase: String,
    known: Option<Vec<u8>>,
) -> Result<OpenVault, VaultError> {
    let passphrase = Zeroizing::new(passphrase);
    let known = self::known(known)?;
    crate::unlock(header_bytes, &passphrase, known.as_ref(), PLATFORM).map(opened)
}

#[wasm_bindgen]
pub fn unlock_with_recovery(
    header_bytes: &[u8],
    recovery_key: String,
    known: Option<Vec<u8>>,
) -> Result<OpenVault, VaultError> {
    let recovery_key = Zeroizing::new(recovery_key);
    let known = self::known(known)?;
    crate::unlock_with_recovery(header_bytes, &recovery_key, known.as_ref(), PLATFORM).map(opened)
}

/// The id of a file that is added to the vault; an existing file has its id in its name.
#[wasm_bindgen]
pub fn new_file_id(random: &mut [u8]) -> Result<FileId, VaultError> {
    FileId::new(&mut Given::new(random)?)
}

#[wasm_bindgen]
impl OpenVault {
    pub fn name(&self) -> Result<String, VaultError> {
        self.0.with(|vault| Ok(vault.name().to_string()))
    }

    /// What the browser remembers of this vault, for the next `unlock`.
    pub fn known(&self) -> Result<Vec<u8>, VaultError> {
        self.0.with(|vault| Ok(vault.known().to_bytes().to_vec()))
    }

    /// Changes the passphrase; `header_bytes` is the newest header, as the server has it.
    pub fn rewrap_header(
        &self,
        header_bytes: &[u8],
        new_passphrase: String,
        known: Option<Vec<u8>>,
        random: &mut [u8],
    ) -> Result<ChangedHeader, VaultError> {
        let new_passphrase = Zeroizing::new(new_passphrase);
        let mut random = Given::new(random)?;
        let known = self::known(known)?;
        let changed = self.0.with(|vault| {
            crate::rewrap_header(
                vault,
                header_bytes,
                &new_passphrase,
                KdfParams::default(),
                known.as_ref(),
                &mut random,
            )
        })?;
        Ok(ChangedHeader {
            header_bytes: changed.header_bytes,
            known: changed.known.to_bytes().to_vec(),
        })
    }

    /// Replaces the recovery key; `passphrase` must open `header_bytes`, the newest header as the server has it.
    pub fn new_recovery_key(
        &self,
        header_bytes: &[u8],
        passphrase: String,
        known: Option<Vec<u8>>,
        random: &mut [u8],
    ) -> Result<RenewedRecovery, VaultError> {
        let passphrase = Zeroizing::new(passphrase);
        let mut random = Given::new(random)?;
        let known = self::known(known)?;
        let renewed = self.0.with(|vault| {
            crate::new_recovery_key(
                vault,
                header_bytes,
                &passphrase,
                known.as_ref(),
                &mut random,
            )
        })?;
        Ok(RenewedRecovery {
            header_bytes: renewed.header_bytes,
            recovery_key: String::from(renewed.recovery_key.as_str()),
            known: renewed.known.to_bytes().to_vec(),
        })
    }

    /// Starts a new revision of a file; `envelope()` of the stream goes into its `client_meta`.
    pub fn begin_encrypt(
        &self,
        file_id: &FileId,
        plaintext_len: u64,
        max_file_bytes: u64,
        random: &mut [u8],
    ) -> Result<FileStream, VaultError> {
        self.0.begin_encrypt(
            file_id,
            plaintext_len,
            max_file_bytes,
            &mut Given::new(random)?,
        )
    }

    /// `file_id` comes from the file's name, `envelope` from `client_meta` of the revision.
    pub fn begin_decrypt(
        &self,
        file_id: &FileId,
        envelope: String,
    ) -> Result<FileStream, VaultError> {
        self.0.begin_decrypt(file_id, envelope)
    }

    pub fn seal_file_name(
        &self,
        name: &str,
        file_id: &FileId,
        random: &mut [u8],
    ) -> Result<String, VaultError> {
        let mut random = Given::new(random)?;
        self.0
            .with(|vault| crate::seal_name(vault, name, Some(file_id), &mut random))
    }

    pub fn seal_folder_name(&self, name: &str, random: &mut [u8]) -> Result<String, VaultError> {
        let mut random = Given::new(random)?;
        self.0
            .with(|vault| crate::seal_name(vault, name, None, &mut random))
    }

    pub fn open_name(&self, listed: &str, kind: EntryKind) -> Result<EntryName, VaultError> {
        let opened = self.0.with(|vault| crate::open_name(vault, listed, kind))?;
        Ok(EntryName {
            name: opened.name.to_string(),
            file_id: opened.file_id,
            server_suffix: opened.server_suffix,
        })
    }

    /// Wipes every key of this vault and of its open files. The page then ends the Worker.
    pub fn lock(&self) {
        self.0.lock();
    }
}

#[cfg(test)]
mod tests;
