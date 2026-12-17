//! Files of a vault (`vault_format.md`, File envelope, File id, Chunk stream): a fresh key per revision, wrapped under
//! the vault key, and the content as a STREAM of chunks. Nothing here holds more than one chunk.

use alloc::boxed::Box;
use alloc::vec::Vec;

use aead_stream::{NewStream, Nonce, StreamBE32, StreamPrimitive};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::Payload;

use crate::constants::{DEFAULT_CHUNK_SIZE, FORMAT_VERSION};
use crate::header::{VAULT_ID_LEN, VaultId};
use crate::secret::{Key, TAG_LEN, on_wiped_stack, open, random, seal};
use crate::{RandomSource, UnlockedVault, VaultError};

mod envelope;

pub(crate) use envelope::FILE_ID_LEN;
pub use envelope::FileEnvelope;
use envelope::{FileHeader, check_sizes};

const KEY_AAD_LEN: usize = VAULT_ID_LEN + FILE_ID_LEN + 1;
const CHUNK_AAD_LEN: usize = KEY_AAD_LEN + 4 + 8;

type Stream = StreamBE32<XChaCha20Poly1305>;

/// What ties a file's key and content to the file, for all its revisions (owner decision D50). It comes from
/// [`FileId::new`] when a file is added, and from the file's encrypted name afterwards. There is no way to get one
/// out of a [`FileEnvelope`]: a client that trusted it would not notice two files swapped by the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
#[cfg_attr(feature = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
pub struct FileId(pub(crate) [u8; FILE_ID_LEN]);

impl FileId {
    pub fn new(source: &mut dyn RandomSource) -> Result<Self, VaultError> {
        random(source).map(Self)
    }
}

/// The associated data of the wrapped file key; not the parent folder, so a move needs no new wrap.
fn key_binding(vault_id: &VaultId, file_id: &FileId) -> [u8; KEY_AAD_LEN] {
    let mut bytes = [0; KEY_AAD_LEN];
    let (vault_part, rest) = bytes.split_at_mut(VAULT_ID_LEN);
    let (file_part, version_part) = rest.split_at_mut(FILE_ID_LEN);
    vault_part.copy_from_slice(vault_id);
    file_part.copy_from_slice(&file_id.0);
    version_part[0] = FORMAT_VERSION;
    bytes
}

/// The content key, the place in the stream and how much is left. Both directions know the length from the start,
/// so the last chunk is known by its place and never by what the other side says.
struct Chunks {
    /// On the heap: moving the encryptor or decryptor then copies no key bytes.
    stream: Box<Stream>,
    binding: [u8; CHUNK_AAD_LEN],
    header: FileHeader,
    next: u64,
    failed: Option<VaultError>,
}

impl Chunks {
    fn new(vault_id: &VaultId, file_id: &FileId, header: FileHeader, file_key: &Key) -> Self {
        let mut binding = [0; CHUNK_AAD_LEN];
        let (key_part, rest) = binding.split_at_mut(KEY_AAD_LEN);
        let (size_part, length_part) = rest.split_at_mut(4);
        key_part.copy_from_slice(&key_binding(vault_id, file_id));
        size_part.copy_from_slice(&header.chunk_size.to_be_bytes());
        length_part.copy_from_slice(&header.plaintext_len.to_be_bytes());
        let nonce = Nonce::<XChaCha20Poly1305, Stream>::from(header.nonce_prefix);
        Self {
            stream: Box::new(Stream::new(file_key.bytes().into(), &nonce)),
            binding,
            header,
            next: 0,
            failed: None,
        }
    }

    /// Runs `step` on the next chunk: its number, whether it is the last one, and its plaintext length. `None` when
    /// every chunk is done. After an error every later call returns that error.
    fn step(
        &mut self,
        step: impl FnOnce(&Self, u32, bool, usize) -> Result<Vec<u8>, VaultError>,
        after_the_last: VaultError,
    ) -> Result<Vec<u8>, VaultError> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let outcome = match u32::try_from(self.next) {
            Ok(index) if self.next < self.header.chunks() => {
                let last = self.next + 1 == self.header.chunks();
                on_wiped_stack(|| step(self, index, last, self.header.chunk_len(self.next)))
            }
            _ => Err(after_the_last),
        };
        match &outcome {
            Ok(_) => self.next += 1,
            Err(error) => self.failed = Some(*error),
        }
        outcome
    }

    fn finish(&self, incomplete: VaultError) -> Result<(), VaultError> {
        match self.failed {
            Some(error) => Err(error),
            None if self.next == self.header.chunks() => Ok(()),
            None => Err(incomplete),
        }
    }
}

/// Encrypts one revision of a file.
pub struct FileEncryptor(Chunks);

impl FileEncryptor {
    /// Plaintext bytes in every chunk but the last.
    pub fn chunk_size(&self) -> u32 {
        self.0.header.chunk_size
    }

    /// Encrypts the next chunk. Every chunk but the last holds exactly [`chunk_size`](Self::chunk_size) bytes, the
    /// last one what is left; an empty file is one empty chunk.
    pub fn next_chunk(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, VaultError> {
        self.0.step(
            |chunks, index, last, expected| {
                if plaintext.len() > chunks.header.chunk_size as usize
                    || (!last && plaintext.len() != expected)
                {
                    return Err(VaultError::ChunkSize);
                }
                if plaintext.len() != expected {
                    return Err(VaultError::LengthMismatch);
                }
                let payload = Payload {
                    msg: plaintext,
                    aad: &chunks.binding,
                };
                chunks
                    .stream
                    .encrypt(index, last, payload)
                    .map_err(|_| VaultError::ChunkSize)
            },
            VaultError::LengthMismatch,
        )
    }

    /// Confirms that the whole declared length went through. A revision whose `finish` failed must not be committed.
    pub fn finish(self) -> Result<(), VaultError> {
        self.0.finish(VaultError::LengthMismatch)
    }
}

/// Decrypts one revision of a file. What it returned before an error is genuine, but the file is complete only when
/// [`finish`](Self::finish) returns `Ok`.
pub struct FileDecryptor(Chunks);

impl FileDecryptor {
    /// Ciphertext bytes in every chunk but the last.
    pub fn chunk_size(&self) -> u32 {
        self.0.header.chunk_size + TAG_LEN as u32
    }

    /// Decrypts the next chunk: [`chunk_size`](Self::chunk_size) bytes of the stream, or what is left of it. A chunk
    /// that is too short means that the stream ends early (`Truncated`); bytes after the last chunk are
    /// `TrailingData`.
    pub fn next_chunk(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>, VaultError> {
        self.0.step(
            |chunks, index, last, expected| {
                let expected = expected + TAG_LEN;
                if ciphertext.len() < expected {
                    return Err(VaultError::Truncated);
                }
                if ciphertext.len() > expected {
                    return Err(if last {
                        VaultError::TrailingData
                    } else {
                        VaultError::ChunkSize
                    });
                }
                let payload = Payload {
                    msg: ciphertext,
                    aad: &chunks.binding,
                };
                chunks
                    .stream
                    .decrypt(index, last, payload)
                    .map_err(|_| VaultError::ChunkAuthFailed { index })
            },
            VaultError::TrailingData,
        )
    }

    pub fn finish(self) -> Result<(), VaultError> {
        self.0.finish(VaultError::Truncated)
    }
}

/// Starts a new revision of a file: a fresh random key and nonce prefix, and the envelope that the client commits
/// with the revision. `plaintext_len` above `max_file_bytes` is `TooLarge`.
pub fn begin_encrypt(
    vault: &UnlockedVault,
    file_id: &FileId,
    plaintext_len: u64,
    max_file_bytes: u64,
    source: &mut dyn RandomSource,
) -> Result<(FileEncryptor, FileEnvelope), VaultError> {
    if plaintext_len > max_file_bytes {
        return Err(VaultError::TooLarge {
            limit: max_file_bytes,
        });
    }
    on_wiped_stack(|| begin_encrypt_with(vault, file_id, plaintext_len, DEFAULT_CHUNK_SIZE, source))
}

/// [`begin_encrypt`] with a chunk size of the caller's choice, for the tests of the format's bounds.
pub(crate) fn begin_encrypt_with(
    vault: &UnlockedVault,
    file_id: &FileId,
    plaintext_len: u64,
    chunk_size: u32,
    source: &mut dyn RandomSource,
) -> Result<(FileEncryptor, FileEnvelope), VaultError> {
    check_sizes(chunk_size, plaintext_len)?;
    // The order of the random bytes is part of the format (`vault_format.md`).
    let file_key = Key::random(source)?;
    let header = FileHeader {
        file_id: file_id.0,
        chunk_size,
        plaintext_len,
        nonce_prefix: random(source)?,
    };
    let wrapped_key = seal(
        &vault.key,
        &random(source)?,
        &key_binding(&vault.known.vault_id, file_id),
        file_key.bytes(),
    );
    let chunks = Chunks::new(&vault.known.vault_id, file_id, header, &file_key);
    Ok((
        FileEncryptor(chunks),
        FileEnvelope {
            header,
            wrapped_key,
        },
    ))
}

/// Opens a revision of a file. `file_id` is the id the client expects, from the file's encrypted name; an envelope
/// of another file or another vault is `WrappedKeyRejected`.
pub fn begin_decrypt(
    vault: &UnlockedVault,
    file_id: &FileId,
    envelope: &FileEnvelope,
) -> Result<FileDecryptor, VaultError> {
    if envelope.header.file_id != file_id.0 {
        return Err(VaultError::WrappedKeyRejected);
    }
    on_wiped_stack(|| {
        let mut file_key = Key::zeroed();
        open(
            &vault.key,
            &key_binding(&vault.known.vault_id, file_id),
            &envelope.wrapped_key,
            file_key.bytes_mut(),
        )
        .ok_or(VaultError::WrappedKeyRejected)?;
        Ok(FileDecryptor(Chunks::new(
            &vault.known.vault_id,
            file_id,
            envelope.header,
            &file_key,
        )))
    })
}

#[cfg(test)]
mod tests;
