//! Names of the files and folders in a vault (`vault_format.md`, Encrypted names; owner decision D54). Every sealed
//! name has the same length, so the server sees neither how long a name is nor whether it names a file.

use alloc::string::String;
use core::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use zeroize::Zeroizing;

use crate::constants::{ENTRY_NAME_MAX_BYTES, FORMAT_VERSION, SEALED_NAME_LEN};
use crate::file::FILE_ID_LEN;
use crate::header::VaultId;
use crate::secret::{SEAL_OVERHEAD, on_wiped_stack, open, random, seal};
use crate::{FileId, RandomSource, UnlockedVault, VaultError};

const KEY_CONTEXT: &str = "sunnycloud vault names v1";
/// File id, length of the name, the name with zeros after it.
const CONTENT_LEN: usize = FILE_ID_LEN + 1 + ENTRY_NAME_MAX_BYTES;
const SEALED_LEN: usize = CONTENT_LEN + SEAL_OVERHEAD;
const BYTES_LEN: usize = 1 + SEALED_LEN;

// base64url writes three bytes as four characters: no padding and no unused bits, so one name has one text.
const _: () = assert!(BYTES_LEN.is_multiple_of(3) && SEALED_NAME_LEN == BYTES_LEN / 3 * 4);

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

/// Encrypts the name of a file, with its id, or of a folder (`file_id` is `None`): always [`SEALED_NAME_LEN`]
/// characters, different at every call. A name above [`ENTRY_NAME_MAX_BYTES`] is `TooLarge`. The server cannot check
/// what it cannot read, so the caller first applies the name rules that hold outside a vault.
pub fn seal_name(
    vault: &UnlockedVault,
    name: &str,
    file_id: Option<&FileId>,
    source: &mut dyn RandomSource,
) -> Result<String, VaultError> {
    if name.len() > ENTRY_NAME_MAX_BYTES {
        return Err(VaultError::TooLarge {
            limit: ENTRY_NAME_MAX_BYTES as u64,
        });
    }
    on_wiped_stack(|| {
        let mut content = Zeroizing::new([0; CONTENT_LEN]);
        let (id_part, name_part) = content.split_at_mut(FILE_ID_LEN);
        let kind = match file_id {
            Some(file_id) => {
                id_part.copy_from_slice(&file_id.0);
                EntryKind::File
            }
            None => EntryKind::Folder,
        };
        name_part[0] = name.len() as u8;
        name_part[1..=name.len()].copy_from_slice(name.as_bytes());

        let mut bytes = [FORMAT_VERSION; BYTES_LEN];
        bytes[1..].copy_from_slice(&seal::<SEALED_LEN>(
            &vault.key.derive(KEY_CONTEXT),
            &random(source)?,
            binding(kind, &vault.known.vault_id).as_ref(),
            content.as_slice(),
        ));
        Ok(URL_SAFE_NO_PAD.encode(bytes))
    })
}

/// Reads a name as the server lists it. A name that was altered, belongs to another vault or to an entry of the
/// other kind, or was never sealed is `NameRejected`.
pub fn open_name(
    vault: &UnlockedVault,
    listed: &str,
    kind: EntryKind,
) -> Result<OpenedName, VaultError> {
    let (sealed, server_suffix) = listed
        .split_at_checked(SEALED_NAME_LEN)
        .ok_or(VaultError::NameRejected)?;
    let mut bytes = [0; BYTES_LEN];
    if URL_SAFE_NO_PAD.decode_slice(sealed, &mut bytes) != Ok(BYTES_LEN) {
        return Err(VaultError::NameRejected);
    }
    let [version, sealed @ ..] = &bytes;
    if *version != FORMAT_VERSION {
        return Err(VaultError::UnknownVersion);
    }
    on_wiped_stack(|| {
        let mut content = Zeroizing::new([0; CONTENT_LEN]);
        open(
            &vault.key.derive(KEY_CONTEXT),
            binding(kind, &vault.known.vault_id).as_ref(),
            sealed,
            content.as_mut_slice(),
        )
        .ok_or(VaultError::NameRejected)?;
        let (id_part, name_part) = content
            .split_first_chunk::<FILE_ID_LEN>()
            .ok_or(VaultError::NameRejected)?;
        let (name, padding) = name_part[1..]
            .split_at_checked(usize::from(name_part[0]))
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
