use alloc::string::String;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::constants::{CHUNK_SIZE_MAX, CHUNK_SIZE_MIN, FORMAT_VERSION};
use crate::header::take;
use crate::secret::{KEY_LEN, SEAL_OVERHEAD};
use crate::{ParamField, VaultError};

pub(super) const FILE_ID_LEN: usize = 16;
const NONCE_PREFIX_LEN: usize = 19;
const HEADER_LEN: usize = 1 + FILE_ID_LEN + 4 + 8 + NONCE_PREFIX_LEN;
const WRAPPED_KEY_LEN: usize = KEY_LEN + SEAL_OVERHEAD;
pub(super) const ENVELOPE_LEN: usize = HEADER_LEN + WRAPPED_KEY_LEN;
const JSON_KEY: &str = "\"vault_envelope\"";

/// How the content of one revision is cut and encrypted.
#[derive(Clone, Copy)]
pub(super) struct FileHeader {
    pub(super) file_id: [u8; FILE_ID_LEN],
    pub(super) chunk_size: u32,
    pub(super) plaintext_len: u64,
    pub(super) nonce_prefix: [u8; NONCE_PREFIX_LEN],
}

/// The bounds of the two sizes, checked before a file is encrypted and when an envelope is read.
pub(super) fn check_sizes(chunk_size: u32, plaintext_len: u64) -> Result<(), VaultError> {
    if !(CHUNK_SIZE_MIN..=CHUNK_SIZE_MAX).contains(&chunk_size) {
        return Err(VaultError::ParamsOutOfBounds {
            field: ParamField::ChunkSize,
        });
    }
    // The chunk counter of the stream has 32 bits.
    let limit = u64::from(chunk_size) << 32;
    if plaintext_len > limit {
        return Err(VaultError::TooLarge { limit });
    }
    Ok(())
}

impl FileHeader {
    /// Number of chunks; an empty file has one.
    pub(super) fn chunks(&self) -> u64 {
        self.plaintext_len
            .div_ceil(u64::from(self.chunk_size))
            .max(1)
    }

    /// Plaintext bytes of chunk `index`.
    pub(super) fn chunk_len(&self, index: u64) -> usize {
        let before = index * u64::from(self.chunk_size);
        (self.plaintext_len - before).min(u64::from(self.chunk_size)) as usize
    }
}

/// What the server keeps beside a revision: how to read its content, and its key, locked with the vault key. It is
/// public data; the client stores its JSON form in `client_meta`.
pub struct FileEnvelope {
    pub(super) header: FileHeader,
    pub(super) wrapped_key: [u8; WRAPPED_KEY_LEN],
}

impl FileEnvelope {
    /// The length of the content once decrypted, as the envelope states it. Only a decryption that finished proves
    /// it.
    pub fn plaintext_len(&self) -> u64 {
        self.header.plaintext_len
    }

    pub(super) fn to_bytes(&self) -> [u8; ENVELOPE_LEN] {
        let mut bytes = [0; ENVELOPE_LEN];
        let mut rest = bytes.as_mut_slice();
        for field in [
            &[FORMAT_VERSION][..],
            &self.header.file_id,
            &self.header.chunk_size.to_be_bytes(),
            &self.header.plaintext_len.to_be_bytes(),
            &self.header.nonce_prefix,
            &self.wrapped_key,
        ] {
            let (place, tail) = rest.split_at_mut(field.len());
            place.copy_from_slice(field);
            rest = tail;
        }
        bytes
    }

    pub(super) fn from_bytes(bytes: &[u8]) -> Result<Self, VaultError> {
        let version = *bytes.first().ok_or(VaultError::HeaderMalformed)?;
        if version != FORMAT_VERSION {
            return Err(VaultError::UnknownVersion);
        }
        if bytes.len() != ENVELOPE_LEN {
            return Err(VaultError::HeaderMalformed);
        }
        let mut rest = &bytes[1..];
        let header = FileHeader {
            file_id: take(&mut rest)?,
            chunk_size: u32::from_be_bytes(take(&mut rest)?),
            plaintext_len: u64::from_be_bytes(take(&mut rest)?),
            nonce_prefix: take(&mut rest)?,
        };
        check_sizes(header.chunk_size, header.plaintext_len)?;
        Ok(Self {
            header,
            wrapped_key: take(&mut rest)?,
        })
    }

    /// The `client_meta` of the revision: always 181 bytes.
    pub fn to_json(&self) -> String {
        let mut json = String::from("{");
        json.push_str(JSON_KEY);
        json.push_str(":\"");
        URL_SAFE_NO_PAD.encode_string(self.to_bytes(), &mut json);
        json.push_str("\"}");
        json
    }

    /// Reads `client_meta` as the server returns it: one object with this one key, in any JSON spacing. base64url
    /// needs no JSON escape, so a value with one is refused.
    pub fn from_json(json: &str) -> Result<Self, VaultError> {
        let value = json_value(json).ok_or(VaultError::HeaderMalformed)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(value)
            .map_err(|_| VaultError::HeaderMalformed)?;
        Self::from_bytes(&bytes)
    }
}

/// The text between the quotes of the object's only value.
fn json_value(json: &str) -> Option<&str> {
    let spaces = [' ', '\t', '\n', '\r'];
    let mut rest = json;
    for part in ["{", JSON_KEY, ":", "\""] {
        rest = rest.trim_start_matches(spaces).strip_prefix(part)?;
    }
    for part in ["}", "\""] {
        rest = rest.trim_end_matches(spaces).strip_suffix(part)?;
    }
    Some(rest)
}
