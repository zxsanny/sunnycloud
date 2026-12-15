use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use zeroize::Zeroizing;

use crate::constants::{KDF_M_COST_NATIVE_CAP_KIB, KDF_M_COST_SHARED_CAP_KIB};
use crate::header::{
    Header, UnverifiedHeader, commitment, recovery_wrapping_key, seal_name, wrap_vault_key,
};
use crate::kdf::{Kdf, KdfParams, argon2id};
use crate::passphrase::check_prepared;
use crate::prepare::prepared;
use crate::recovery::{from_text, to_text};
use crate::secret::Key;
use crate::{RandomSource, UnlockedVault, VaultError};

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
    /// What the client pins once the server has accepted the header.
    pub generation: u64,
}

fn random<const N: usize>(source: &mut dyn RandomSource) -> Result<[u8; N], VaultError> {
    let mut bytes = [0; N];
    source.fill(&mut bytes)?;
    Ok(bytes)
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
    create_vault_with(passphrase, name, params, source, &mut argon2id)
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
        commitment: commitment(&key, &vault_id),
    };
    Ok(NewVault {
        header_bytes: header.sealed_bytes(&key),
        recovery_key: recovery_text,
        vault: UnlockedVault {
            vault_id,
            generation: header.generation,
            name: Zeroizing::new(String::from(name)),
            key,
        },
    })
}

/// Changes the passphrase: takes the newest header, as the server has it, and returns the next one. The vault key,
/// the recovery key and every file stay as they are. The header must belong to the open vault and must not be older
/// than the vault or than `pinned_generation`.
pub fn rewrap_header(
    vault: &UnlockedVault,
    header_bytes: &[u8],
    new_passphrase: &str,
    params: KdfParams,
    pinned_generation: Option<u64>,
    source: &mut dyn RandomSource,
) -> Result<RewrappedHeader, VaultError> {
    rewrap_header_with(
        vault,
        header_bytes,
        new_passphrase,
        params,
        pinned_generation,
        source,
        &mut argon2id,
    )
}

pub(crate) fn rewrap_header_with(
    vault: &UnlockedVault,
    header_bytes: &[u8],
    new_passphrase: &str,
    params: KdfParams,
    pinned_generation: Option<u64>,
    source: &mut dyn RandomSource,
    kdf: Kdf<'_>,
) -> Result<RewrappedHeader, VaultError> {
    params.check(KDF_M_COST_SHARED_CAP_KIB)?;
    // The old costs are replaced and never used here, so the widest cap is enough.
    let unverified = UnverifiedHeader::read(header_bytes, KDF_M_COST_NATIVE_CAP_KIB)?;
    let newest = pinned_generation.map_or(vault.generation, |pin| pin.max(vault.generation));
    unverified.check_generation(Some(newest))?;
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
    Ok(RewrappedHeader {
        header_bytes: next.sealed_bytes(&vault.key),
        generation,
    })
}

#[cfg(test)]
mod tests;
