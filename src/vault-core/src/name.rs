//! Names of the files and folders in a vault (`vault_format.md`, Encrypted names; owner decisions D54 and D73). Every
//! new sealed name has the same length, so the server sees neither how long a name is nor whether it names a file.

use alloc::string::String;
use core::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use icu_normalizer::ComposingNormalizerBorrowed;
use zeroize::Zeroizing;

use crate::constants::{
    ENTRY_NAME_MAX_CHARS, FORMAT_VERSION, NAME_VERSION, SEALED_NAME_LEN, SEALED_NAME_V1_LEN,
};
use crate::file::FILE_ID_LEN;
use crate::header::VaultId;
use crate::secret::{SEAL_OVERHEAD, on_wiped_stack, open, random, seal};
use crate::{FileId, RandomSource, UnlockedVault, VaultError};

/// Room for [`ENTRY_NAME_MAX_CHARS`] of the longest characters of UTF-8.
const NAME_ROOM: usize = ENTRY_NAME_MAX_CHARS * 4;
/// File id, length of the name in two bytes, the name with zeros after it.
const CONTENT_LEN: usize = FILE_ID_LEN + 2 + NAME_ROOM;
const SEALED_LEN: usize = CONTENT_LEN + SEAL_OVERHEAD;
const BYTES_LEN: usize = 1 + SEALED_LEN;

// base64url writes three bytes as four characters: no padding and no unused bits, so one name has one text.
const _: () = assert!(BYTES_LEN.is_multiple_of(3) && SEALED_NAME_LEN == BYTES_LEN / 3 * 4);
const _: () = assert!(SEALED_NAME_V1_LEN.is_multiple_of(4) && SEALED_NAME_V1_LEN < SEALED_NAME_LEN);

/// How a version writes a name. The length of the text tells them apart: a listed name of version 1 never has more
/// than 255 bytes.
struct Form {
    version: u8,
    key_context: &'static str,
    text_len: usize,
    /// Bytes of the name's length, high byte first.
    length_len: usize,
}

const V1: Form = Form {
    version: FORMAT_VERSION,
    key_context: "sunnycloud vault names v1",
    text_len: SEALED_NAME_V1_LEN,
    length_len: 1,
};
const V2: Form = Form {
    version: NAME_VERSION,
    key_context: "sunnycloud vault names v2",
    text_len: SEALED_NAME_LEN,
    length_len: 2,
};

/// What a listed entry is. The server says it, and the name proves it: a file's name does not open as a folder's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
pub enum EntryKind {
    File,
    Folder,
}

/// A name as the person gave it.
pub struct OpenedName {
    pub name: Zeroizing<String>,
    /// The id to pass to [`begin_decrypt`](crate::begin_decrypt); `None` for a folder.
    pub file_id: Option<FileId>,
    /// What the server wrote after the sealed name of a conflict copy, such as ` (conflict copy 2026-11-05 14-30
    /// laptop)`; empty for every other entry. A copy of a copy can begin with a cut piece of the earlier one. It is the
    /// server's word: show it as text, never as part of the name.
    pub server_suffix: String,
}

impl fmt::Debug for OpenedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenedName").finish_non_exhaustive()
    }
}

fn binding(kind: EntryKind, vault_id: &VaultId) -> impl AsRef<[u8]> {
    let label: &[u8] = match kind {
        EntryKind::File => b"file name",
        EntryKind::Folder => b"folder name",
    };
    [label, vault_id].concat()
}

/// `TooLarge` for a name above the limit. A name within it that was typed in pieces (a letter and its accents apart) can
/// still need more than [`NAME_ROOM`]: then its composed spelling, which looks the same and always fits.
fn shorter_spelling(name: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
    // NFC never makes more characters than there were bytes.
    if name.len() <= ENTRY_NAME_MAX_CHARS {
        return Ok(None);
    }
    let composed = || ComposingNormalizerBorrowed::new_nfc().normalize_iter(name.chars());
    if composed().nth(ENTRY_NAME_MAX_CHARS).is_some() {
        return Err(VaultError::TooLarge {
            limit: ENTRY_NAME_MAX_CHARS as u64,
        });
    }
    Ok((name.len() > NAME_ROOM).then(|| {
        // Its final size from the start, so no copy is left behind unwiped.
        let mut spelling = Zeroizing::new(String::with_capacity(NAME_ROOM));
        spelling.extend(composed());
        spelling
    }))
}

/// Encrypts the name of a file, with its id, or of a folder (`file_id` is `None`): always [`SEALED_NAME_LEN`]
/// characters, different at every call. A name above [`ENTRY_NAME_MAX_CHARS`] is `TooLarge`. The server cannot check
/// what it cannot read, so the caller first applies the name rules that hold outside a vault.
pub fn seal_name(
    vault: &UnlockedVault,
    name: &str,
    file_id: Option<&FileId>,
    source: &mut dyn RandomSource,
) -> Result<String, VaultError> {
    let composed = on_wiped_stack(|| shorter_spelling(name))?;
    let name = composed.as_ref().map_or(name, |composed| composed.as_str());
    on_wiped_stack(|| {
        let mut content = Zeroizing::new([0; CONTENT_LEN]);
        let (id_part, rest) = content.split_at_mut(FILE_ID_LEN);
        let kind = match file_id {
            Some(file_id) => {
                id_part.copy_from_slice(&file_id.0);
                EntryKind::File
            }
            None => EntryKind::Folder,
        };
        let (length, name_part) = rest.split_at_mut(V2.length_len);
        length.copy_from_slice(&(name.len() as u16).to_be_bytes());
        name_part[..name.len()].copy_from_slice(name.as_bytes());

        let mut bytes = [V2.version; BYTES_LEN];
        bytes[1..].copy_from_slice(&seal::<SEALED_LEN>(
            &vault.key.derive(V2.key_context),
            &random(source)?,
            binding(kind, &vault.known.vault_id).as_ref(),
            content.as_slice(),
        ));
        Ok(URL_SAFE_NO_PAD.encode(bytes))
    })
}

/// Reads a name as the server lists it, of either version. A name that was altered, belongs to another vault or to an
/// entry of the other kind, or was never sealed is `NameRejected`.
pub fn open_name(
    vault: &UnlockedVault,
    listed: &str,
    kind: EntryKind,
) -> Result<OpenedName, VaultError> {
    let form = if listed.len() < V2.text_len { V1 } else { V2 };
    let (text, server_suffix) = listed
        .split_at_checked(form.text_len)
        .ok_or(VaultError::NameRejected)?;
    let mut bytes = [0; BYTES_LEN];
    let bytes_len = form.text_len / 4 * 3;
    if URL_SAFE_NO_PAD.decode_slice(text, &mut bytes) != Ok(bytes_len) {
        return Err(VaultError::NameRejected);
    }
    let (version, sealed) = (bytes[0], &bytes[1..bytes_len]);
    if version != form.version {
        // A version this build knows, at the length of the other one: the name was cut or put together.
        let is_known = [V1.version, V2.version].contains(&version);
        return Err(if is_known {
            VaultError::NameRejected
        } else {
            VaultError::UnknownVersion
        });
    }
    on_wiped_stack(|| {
        let mut content = Zeroizing::new([0; CONTENT_LEN]);
        let content = &mut content[..sealed.len() - SEAL_OVERHEAD];
        open(
            &vault.key.derive(form.key_context),
            binding(kind, &vault.known.vault_id).as_ref(),
            sealed,
            content,
        )
        .ok_or(VaultError::NameRejected)?;
        let (id_part, rest) = content
            .split_first_chunk::<FILE_ID_LEN>()
            .ok_or(VaultError::NameRejected)?;
        let (length, name_part) = rest.split_at(form.length_len);
        let length = length
            .iter()
            .fold(0, |length, byte| length << 8 | usize::from(*byte));
        let (name, padding) = name_part
            .split_at_checked(length)
            .ok_or(VaultError::NameRejected)?;
        if padding.iter().any(|byte| *byte != 0) {
            return Err(VaultError::NameRejected);
        }
        let name = core::str::from_utf8(name).map_err(|_| VaultError::NameRejected)?;
        Ok(OpenedName {
            name: Zeroizing::new(String::from(name)),
            file_id: match kind {
                EntryKind::File => Some(FileId(*id_part)),
                EntryKind::Folder => None,
            },
            server_suffix: String::from(server_suffix),
        })
    })
}

#[cfg(test)]
mod tests;
