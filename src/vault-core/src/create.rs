use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use zeroize::Zeroizing;

use crate::constants::{KDF_M_COST_NATIVE_CAP_KIB, KDF_M_COST_SHARED_CAP_KIB};
use crate::header::{
    Header, UnverifiedHeader, commitment, recovery_wrapping_key, seal_name, wrap_vault_key,
};
use crate::kdf::{Kdf, KdfParams, Platform, argon2id};
use crate::passphrase::check_prepared;
use crate::prepare::prepared;
use crate::recovery::{from_text, to_text};
use crate::secret::{Key, on_wiped_stack, random};
use crate::unlock::{allow, unlock_with};
use crate::{KnownVault, RandomSource, UnlockedVault, VaultError};

/// A vault just made.
pub struct NewVault {
    /// What the server stores.
    pub header_bytes: Vec<u8>,
    /// The only copy of the recovery key, as text to show once. The crate keeps none.
    pub recovery_key: Zeroizing<String>,
    pub vault: UnlockedVault,
}

impl fmt::Debug for NewVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewVault")
            .field("vault", &self.vault)
            .finish_non_exhaustive()
    }
}

/// A header with a new passphrase.
#[derive(Debug)]
pub struct RewrappedHeader {
    pub header_bytes: Vec<u8>,
    /// What the app remembers once the server has accepted the header, and not before.
    pub known: KnownVault,
}

/// Makes a vault: a random vault key, locked once with the passphrase and once with a random recovery key. The
/// passphrase goes through [`check_passphrase`](crate::check_passphrase); `name` has at most 255 UTF-8 bytes and may
/// be empty. Nothing is derived or returned when a check or the random source fails.
pub fn create_vault(
    passphrase: &str,
    name: &str,
    params: KdfParams,
    source: &mut dyn RandomSource,
) -> Result<NewVault, VaultError> {
    on_wiped_stack(|| create_vault_with(passphrase, name, params, source, &mut argon2id))
}

pub(crate) fn create_vault_with(
    passphrase: &str,
    name: &str,
    params: KdfParams,
    source: &mut dyn RandomSource,
    kdf: Kdf<'_>,
) -> Result<NewVault, VaultError> {
    params.check(KDF_M_COST_SHARED_CAP_KIB)?;
    let passphrase = prepared(passphrase);
    check_prepared(&passphrase)?;
    // The order of the random bytes is part of the format (`vault_format.md`): the test vectors replay them.
    let vault_id = random(source)?;
    let key = Key::random(source)?;
    let recovery_key = Key::random(source)?;
    let salt = random(source)?;
    let passphrase_nonce = random(source)?;
    let recovery_nonce = random(source)?;
    let name_nonce = random(source)?;

    let sealed_name = seal_name(&key, &name_nonce, &vault_id, name)?;
    let recovery_text = to_text(&recovery_key);
    // The person gets this text once and needs it when everything else is lost, so it is read back first.
    let wrapping_key = recovery_wrapping_key(&from_text(&recovery_text)?);
    let passphrase_key = kdf(passphrase.as_bytes(), &params, &salt)?;
    let header = Header {
        generation: 1,
        vault_id,
        params,
        salt,
        passphrase_wrap: wrap_vault_key(&passphrase_key, &passphrase_nonce, &vault_id, &key),
        recovery_wrap: wrap_vault_key(&wrapping_key, &recovery_nonce, &vault_id, &key),
        name: sealed_name,
        commitment: *commitment(&key, &vault_id).bytes(),
    };
    let (header_bytes, known) = header.sealed(&key);
    Ok(NewVault {
        header_bytes,
        recovery_key: recovery_text,
        vault: UnlockedVault {
            known,
            name: Zeroizing::new(String::from(name)),
            key,
        },
    })
}

/// Changes the passphrase: takes the newest header, as the server has it, and returns the next one. The vault key,
/// the recovery key and every file stay as they are. The header must be the one that the vault was opened with
/// or a newer one, and the same holds for `known`, what the device remembers of the vault.
pub fn rewrap_header(
    vault: &UnlockedVault,
    header_bytes: &[u8],
    new_passphrase: &str,
    params: KdfParams,
    known: Option<&KnownVault>,
    source: &mut dyn RandomSource,
) -> Result<RewrappedHeader, VaultError> {
    on_wiped_stack(|| {
        rewrap_header_with(
            vault,
            header_bytes,
            new_passphrase,
            params,
            known,
            source,
            &mut argon2id,
        )
    })
}

pub(crate) fn rewrap_header_with(
    vault: &UnlockedVault,
    header_bytes: &[u8],
    new_passphrase: &str,
    params: KdfParams,
    known: Option<&KnownVault>,
    source: &mut dyn RandomSource,
    kdf: Kdf<'_>,
) -> Result<RewrappedHeader, VaultError> {
    params.check(KDF_M_COST_SHARED_CAP_KIB)?;
    // The old costs are replaced and never used here, so the widest cap is enough.
    let unverified = UnverifiedHeader::read(header_bytes, KDF_M_COST_NATIVE_CAP_KIB)?;
    allow(Some(&vault.known), &unverified)?;
    allow(known, &unverified)?;
    let current = unverified.verify(&vault.key)?;
    let generation = current
        .generation
        .checked_add(1)
        .ok_or(VaultError::GenerationExhausted)?;
    let passphrase = prepared(new_passphrase);
    check_prepared(&passphrase)?;
    let salt = random(source)?;
    let nonce = random(source)?;
    let passphrase_key = kdf(passphrase.as_bytes(), &params, &salt)?;
    let next = Header {
        generation,
        params,
        salt,
        passphrase_wrap: wrap_vault_key(&passphrase_key, &nonce, &current.vault_id, &vault.key),
        ..current
    };
    let (header_bytes, known) = next.sealed(&vault.key);
    Ok(RewrappedHeader {
        header_bytes,
        known,
    })
}

/// A header with a new recovery key.
pub struct NewRecoveryKey {
    pub header_bytes: Vec<u8>,
    /// The only copy of the new recovery key, as text to show once. The crate keeps none.
    pub recovery_key: Zeroizing<String>,
    /// What the app remembers once the server has accepted the header, and not before.
    pub known: KnownVault,
}

impl fmt::Debug for NewRecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewRecoveryKey")
            .field("known", &self.known)
            .finish_non_exhaustive()
    }
}

/// Replaces the recovery key: takes the newest header, as the server has it, and returns the next one, whose
/// recovery wrapping is made with a new random recovery key. The old recovery key opens no newer header; a device
/// that has seen the new header refuses the old one (its generation is lower). The vault key, the passphrase and
/// every file stay as they are. `passphrase` must open `header_bytes`: whoever finds the vault open in a browser
/// cannot take over its recovery without it. `known` is what the device remembers, as for [`rewrap_header`].
pub fn new_recovery_key(
    vault: &UnlockedVault,
    header_bytes: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
    source: &mut dyn RandomSource,
) -> Result<NewRecoveryKey, VaultError> {
    on_wiped_stack(|| {
        new_recovery_key_with(
            vault,
            header_bytes,
            passphrase,
            known,
            source,
            &mut argon2id,
        )
    })
}

pub(crate) fn new_recovery_key_with(
    vault: &UnlockedVault,
    header_bytes: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
    source: &mut dyn RandomSource,
    kdf: Kdf<'_>,
) -> Result<NewRecoveryKey, VaultError> {
    let unverified = UnverifiedHeader::read(header_bytes, KDF_M_COST_NATIVE_CAP_KIB)?;
    allow(Some(&vault.known), &unverified)?;
    allow(known, &unverified)?;
    let current = unverified.verify(&vault.key)?;
    // The passphrase opens this very header to the same vault key, or nothing changes.
    let checked = unlock_with(header_bytes, passphrase, None, Platform::Native, kdf)?;
    if !checked.key.same_as(&vault.key) {
        return Err(VaultError::WrongPassphraseOrTampered);
    }
    let generation = current
        .generation
        .checked_add(1)
        .ok_or(VaultError::GenerationExhausted)?;
    // The order of the random bytes is part of the format, as in `create_vault`: the key, then its nonce.
    let recovery_key = Key::random(source)?;
    let nonce = random(source)?;
    let recovery_text = to_text(&recovery_key);
    // As at creation, the text the person gets is read back before it locks anything.
    let wrapping_key = recovery_wrapping_key(&from_text(&recovery_text)?);
    let next = Header {
        generation,
        recovery_wrap: wrap_vault_key(&wrapping_key, &nonce, &current.vault_id, &vault.key),
        ..current
    };
    let (header_bytes, known) = next.sealed(&vault.key);
    Ok(NewRecoveryKey {
        header_bytes,
        recovery_key: recovery_text,
        known,
    })
}

#[cfg(test)]
mod tests;
