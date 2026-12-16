//! The vault header (`vault_format.md`, Vault header): 557 bytes, every field at a fixed offset. Reading checks
//! version, length and bounds only; what the bytes prove is checked in [`UnverifiedHeader::verify`] with the vault key.

use alloc::string::String;
#[cfg(feature = "passphrase-policy")]
use alloc::vec::Vec;

use zeroize::Zeroizing;

use crate::constants::{FORMAT_VERSION, HEADER_LEN, VAULT_NAME_MAX_BYTES};
use crate::kdf::{KdfParams, SALT_LEN};
use crate::secret::{KEY_LEN, Key, MAC_LEN, Mac, SEAL_OVERHEAD, open};
#[cfg(feature = "passphrase-policy")]
use crate::secret::{NONCE_LEN, seal};
use crate::{KnownVault, VaultError};

const COMMIT_CONTEXT: &[u8] = b"sunnycloud vault commit v1";
const WRAP_CONTEXT: &[u8] = b"sunnycloud vault key wrap v1";
const NAME_CONTEXT: &str = "sunnycloud vault header name v1";
const SEAL_CONTEXT: &str = "sunnycloud vault header seal v1";
const RECOVERY_CONTEXT: &str = "sunnycloud vault recovery wrap v1";

pub(crate) const VAULT_ID_LEN: usize = 16;
pub(crate) const WRAP_LEN: usize = KEY_LEN + SEAL_OVERHEAD;
const PADDED_NAME_LEN: usize = 1 + VAULT_NAME_MAX_BYTES;
const NAME_LEN: usize = PADDED_NAME_LEN + SEAL_OVERHEAD;
/// The bytes the seal covers: everything before it.
const BODY_LEN: usize = HEADER_LEN - MAC_LEN;

pub(crate) type VaultId = [u8; VAULT_ID_LEN];

pub(crate) struct Header {
    pub(crate) generation: u64,
    pub(crate) vault_id: VaultId,
    pub(crate) params: KdfParams,
    pub(crate) salt: [u8; SALT_LEN],
    pub(crate) passphrase_wrap: [u8; WRAP_LEN],
    pub(crate) recovery_wrap: [u8; WRAP_LEN],
    pub(crate) name: [u8; NAME_LEN],
    pub(crate) commitment: [u8; MAC_LEN],
}

/// A header as read, with the seal it came with; nothing in it is proven yet.
pub(crate) struct UnverifiedHeader {
    pub(crate) header: Header,
    seal: [u8; MAC_LEN],
}

/// The next `N` bytes of `rest`.
pub(crate) fn take<const N: usize>(rest: &mut &[u8]) -> Result<[u8; N], VaultError> {
    let (field, tail) = rest
        .split_first_chunk::<N>()
        .ok_or(VaultError::HeaderMalformed)?;
    *rest = tail;
    Ok(*field)
}

fn with_vault_id(context: &[u8], vault_id: &VaultId) -> impl AsRef<[u8]> {
    [context, vault_id].concat()
}

pub(crate) fn commitment(vault_key: &Key, vault_id: &VaultId) -> Mac {
    vault_key.mac(with_vault_id(COMMIT_CONTEXT, vault_id).as_ref())
}

/// The key of the recovery wrap, from the recovery key.
pub(crate) fn recovery_wrapping_key(recovery_key: &Key) -> Key {
    recovery_key.derive(RECOVERY_CONTEXT)
}

/// The vault key out of one of the two wraps; `None` when the wrapping key or any byte is wrong.
pub(crate) fn unwrap_vault_key(
    wrapping_key: &Key,
    vault_id: &VaultId,
    wrap: &[u8; WRAP_LEN],
) -> Option<Key> {
    let mut vault_key = Key::zeroed();
    open(
        wrapping_key,
        with_vault_id(WRAP_CONTEXT, vault_id).as_ref(),
        wrap,
        vault_key.bytes_mut(),
    )?;
    Some(vault_key)
}

impl UnverifiedHeader {
    /// Reads `bytes` and checks, in this order, that they are not empty, the version, the length and the costs
    /// against `m_cost_cap_kib`.
    pub(crate) fn read(bytes: &[u8], m_cost_cap_kib: u32) -> Result<Self, VaultError> {
        let version = *bytes.first().ok_or(VaultError::HeaderMalformed)?;
        if version != FORMAT_VERSION {
            return Err(VaultError::UnknownVersion);
        }
        if bytes.len() != HEADER_LEN {
            return Err(VaultError::HeaderMalformed);
        }
        let mut rest = &bytes[1..];
        let header = Header {
            generation: u64::from_be_bytes(take(&mut rest)?),
            vault_id: take(&mut rest)?,
            params: KdfParams {
                m_cost_kib: u32::from_be_bytes(take(&mut rest)?),
                t_cost: u32::from_be_bytes(take(&mut rest)?),
                p_cost: u32::from_be_bytes(take(&mut rest)?),
            },
            salt: take(&mut rest)?,
            passphrase_wrap: take(&mut rest)?,
            recovery_wrap: take(&mut rest)?,
            name: take(&mut rest)?,
            commitment: take(&mut rest)?,
        };
        header.params.check(m_cost_cap_kib)?;
        Ok(Self {
            header,
            seal: take(&mut rest)?,
        })
    }

    /// What a device that opens this header remembers of it.
    pub(crate) fn known(&self) -> KnownVault {
        KnownVault {
            vault_id: self.header.vault_id,
            generation: self.header.generation,
            seal: self.seal,
        }
    }

    /// Proves the header with the vault key: the key belongs to this vault id (XChaCha20-Poly1305 alone would let a
    /// crafted wrap open to another key), and every byte is as the last holder of the key wrote it.
    pub(crate) fn verify(self, vault_key: &Key) -> Result<Header, VaultError> {
        let expected = commitment(vault_key, &self.header.vault_id);
        if !expected.matches(&self.header.commitment) {
            return Err(VaultError::KeyCommitmentMismatch);
        }
        if !self.header.seal(vault_key).matches(&self.seal) {
            return Err(VaultError::HeaderAuthFailed);
        }
        Ok(self.header)
    }
}

impl Header {
    fn body(&self) -> [u8; BODY_LEN] {
        let mut body = [0; BODY_LEN];
        let mut rest = body.as_mut_slice();
        for field in [
            &[FORMAT_VERSION][..],
            &self.generation.to_be_bytes(),
            &self.vault_id,
            &self.params.m_cost_kib.to_be_bytes(),
            &self.params.t_cost.to_be_bytes(),
            &self.params.p_cost.to_be_bytes(),
            &self.salt,
            &self.passphrase_wrap,
            &self.recovery_wrap,
            &self.name,
            &self.commitment,
        ] {
            let (place, tail) = rest.split_at_mut(field.len());
            place.copy_from_slice(field);
            rest = tail;
        }
        body
    }

    fn seal(&self, vault_key: &Key) -> Mac {
        vault_key.derive(SEAL_CONTEXT).mac(&self.body())
    }

    /// The vault's name out of a verified header.
    pub(crate) fn open_name(&self, vault_key: &Key) -> Result<Zeroizing<String>, VaultError> {
        let mut padded = Zeroizing::new([0; PADDED_NAME_LEN]);
        open(
            &vault_key.derive(NAME_CONTEXT),
            with_vault_id(NAME_CONTEXT.as_bytes(), &self.vault_id).as_ref(),
            &self.name,
            padded.as_mut_slice(),
        )
        .ok_or(VaultError::HeaderMalformed)?;
        let [length, text @ ..] = &*padded;
        let (name, padding) = text.split_at(usize::from(*length));
        if padding.iter().any(|byte| *byte != 0) {
            return Err(VaultError::HeaderMalformed);
        }
        let name = core::str::from_utf8(name).map_err(|_| VaultError::HeaderMalformed)?;
        Ok(Zeroizing::new(String::from(name)))
    }
}

#[cfg(feature = "passphrase-policy")]
impl Header {
    /// The header as stored, its fields and the seal under the vault key, and what a device remembers of it.
    pub(crate) fn sealed(&self, vault_key: &Key) -> (Vec<u8>, KnownVault) {
        let seal = *self.seal(vault_key).bytes();
        let known = KnownVault {
            vault_id: self.vault_id,
            generation: self.generation,
            seal,
        };
        ([&self.body()[..], &seal].concat(), known)
    }
}

#[cfg(feature = "passphrase-policy")]
pub(crate) fn wrap_vault_key(
    wrapping_key: &Key,
    nonce: &[u8; NONCE_LEN],
    vault_id: &VaultId,
    vault_key: &Key,
) -> [u8; WRAP_LEN] {
    let associated_data = with_vault_id(WRAP_CONTEXT, vault_id);
    seal(
        wrapping_key,
        nonce,
        associated_data.as_ref(),
        vault_key.bytes(),
    )
}

/// The encrypted name field; a name above [`VAULT_NAME_MAX_BYTES`] is `TooLarge`.
#[cfg(feature = "passphrase-policy")]
pub(crate) fn seal_name(
    vault_key: &Key,
    nonce: &[u8; NONCE_LEN],
    vault_id: &VaultId,
    name: &str,
) -> Result<[u8; NAME_LEN], VaultError> {
    let length = u8::try_from(name.len()).map_err(|_| VaultError::TooLarge {
        limit: VAULT_NAME_MAX_BYTES as u64,
    })?;
    let mut padded = Zeroizing::new([0; PADDED_NAME_LEN]);
    padded[0] = length;
    padded[1..=name.len()].copy_from_slice(name.as_bytes());
    Ok(seal(
        &vault_key.derive(NAME_CONTEXT),
        nonce,
        with_vault_id(NAME_CONTEXT.as_bytes(), vault_id).as_ref(),
        padded.as_slice(),
    ))
}

#[cfg(test)]
mod tests;
