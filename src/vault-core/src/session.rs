//! An open vault as the browser and phone exports hold it. Their side can keep any number of references to a vault and
//! to the files it has open, so locking has to reach all of them: everything that holds a key is kept in one place
//! here, and `lock` empties it.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::wasm_bindgen;

use crate::{
    FileDecryptor, FileEncryptor, FileEnvelope, FileId, RandomSource, UnlockedVault, VaultError,
    begin_decrypt, begin_encrypt,
};

enum Stream {
    Encrypt(FileEncryptor),
    Decrypt(FileDecryptor),
}

struct Open {
    vault: UnlockedVault,
    streams: BTreeMap<u64, Stream>,
    next: u64,
}

/// `None` once the vault is locked.
type Shared = Arc<Mutex<Option<Open>>>;

/// Also after a panic in another call: a vault that could no longer be locked would keep its key in memory.
fn guard(shared: &Shared) -> MutexGuard<'_, Option<Open>> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An open vault. Every clone is the same one, and `lock` reaches all of them and their files.
#[derive(Clone)]
pub struct Session(Shared);

impl Session {
    pub fn new(vault: UnlockedVault) -> Self {
        Self(Arc::new(Mutex::new(Some(Open {
            vault,
            streams: BTreeMap::new(),
            next: 0,
        }))))
    }

    /// Runs `operation` on the open vault; a locked one is `Closed`.
    pub fn with<T>(
        &self,
        operation: impl FnOnce(&UnlockedVault) -> Result<T, VaultError>,
    ) -> Result<T, VaultError> {
        operation(&guard(&self.0).as_ref().ok_or(VaultError::Closed)?.vault)
    }

    /// Wipes the vault key and the keys of all files still open. Locking twice is fine.
    pub fn lock(&self) {
        guard(&self.0).take();
    }

    pub fn begin_encrypt(
        &self,
        file_id: &FileId,
        plaintext_len: u64,
        max_file_bytes: u64,
        source: &mut dyn RandomSource,
    ) -> Result<FileStream, VaultError> {
        self.open_stream(|vault| {
            let (encryptor, envelope) =
                begin_encrypt(vault, file_id, plaintext_len, max_file_bytes, source)?;
            let chunk_size = encryptor.chunk_size();
            Ok((Stream::Encrypt(encryptor), chunk_size, envelope.to_json()))
        })
    }

    pub fn begin_decrypt(
        &self,
        file_id: &FileId,
        envelope: String,
    ) -> Result<FileStream, VaultError> {
        self.open_stream(|vault| {
            let decryptor = begin_decrypt(vault, file_id, &FileEnvelope::from_json(&envelope)?)?;
            let chunk_size = decryptor.chunk_size();
            Ok((Stream::Decrypt(decryptor), chunk_size, envelope))
        })
    }

    fn open_stream(
        &self,
        begin: impl FnOnce(&UnlockedVault) -> Result<(Stream, u32, String), VaultError>,
    ) -> Result<FileStream, VaultError> {
        let mut shared = guard(&self.0);
        let open = shared.as_mut().ok_or(VaultError::Closed)?;
        let (stream, chunk_size, envelope) = begin(&open.vault)?;
        let id = open.next;
        open.next += 1;
        open.streams.insert(id, stream);
        Ok(FileStream {
            session: Arc::clone(&self.0),
            id,
            chunk_size,
            envelope,
        })
    }
}

/// One file being encrypted or decrypted. Dropping it before the end wipes its key.
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub struct FileStream {
    session: Shared,
    id: u64,
    chunk_size: u32,
    envelope: String,
}

#[cfg_attr(feature = "uniffi", uniffi::export)]
#[cfg_attr(feature = "wasm", wasm_bindgen)]
impl FileStream {
    /// Bytes to pass in every call of `next_chunk` but the last one.
    pub fn chunk_size(&self) -> u32 {
        self.chunk_size
    }

    /// The text for `client_meta` of the revision.
    pub fn envelope(&self) -> String {
        self.envelope.clone()
    }

    /// Encrypts or decrypts the next chunk.
    pub fn next_chunk(&self, chunk: Vec<u8>) -> Result<Vec<u8>, VaultError> {
        let mut shared = guard(&self.session);
        let stream = shared
            .as_mut()
            .and_then(|open| open.streams.get_mut(&self.id));
        match stream.ok_or(VaultError::Closed)? {
            Stream::Encrypt(encryptor) => encryptor.next_chunk(&chunk),
            Stream::Decrypt(decryptor) => decryptor.next_chunk(&chunk),
        }
    }

    /// Ends the file: an error means that it is not complete. Every later call is `Closed`.
    pub fn finish(&self) -> Result<(), VaultError> {
        match self.take().ok_or(VaultError::Closed)? {
            Stream::Encrypt(encryptor) => encryptor.finish(),
            Stream::Decrypt(decryptor) => decryptor.finish(),
        }
    }
}

impl FileStream {
    fn take(&self) -> Option<Stream> {
        guard(&self.session)
            .as_mut()
            .and_then(|open| open.streams.remove(&self.id))
    }
}

impl Drop for FileStream {
    fn drop(&mut self) {
        self.take();
    }
}

#[cfg(test)]
mod tests;
