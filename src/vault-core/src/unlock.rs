use alloc::string::String;
use core::fmt;

use zeroize::Zeroizing;

use crate::header::{UnverifiedHeader, recovery_wrapping_key, unwrap_vault_key};
use crate::kdf::{Kdf, Platform, argon2id};
use crate::prepare::prepared;
use crate::recovery::from_text;
use crate::secret::{Key, on_wiped_stack};
use crate::{KnownVault, VaultError};

/// An open vault. It holds the vault key, so it can be moved but not cloned, `Debug` prints no secret, and the key
/// is wiped when it is dropped.
pub struct UnlockedVault {
    pub(crate) key: Key,
    pub(crate) known: KnownVault,
    pub(crate) name: Zeroizing<String>,
}

impl UnlockedVault {
    /// What the app remembers of this vault and passes to the next [`unlock`].
    pub fn known(&self) -> KnownVault {
        self.known
    }

    /// The vault's name; empty when it has none.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Debug for UnlockedVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnlockedVault")
            .field("generation", &self.known.generation)
            .finish_non_exhaustive()
    }
}

/// Opens a vault with its passphrase. The header comes from an untrusted server: its version, length and costs, and
/// that it is the vault this device knows, are checked before any key derivation (AC-61). `known` is what the device
/// remembers of the vault; `None`, for a device that never opened it, accepts any.
pub fn unlock(
    header_bytes: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
    platform: Platform,
) -> Result<UnlockedVault, VaultError> {
    on_wiped_stack(|| unlock_with(header_bytes, passphrase, known, platform, &mut argon2id))
}

pub(crate) fn unlock_with(
    header_bytes: &[u8],
    passphrase: &str,
    known: Option<&KnownVault>,
    platform: Platform,
    kdf: Kdf<'_>,
) -> Result<UnlockedVault, VaultError> {
    let unverified = UnverifiedHeader::read(header_bytes, platform.m_cost_cap_kib())?;
    allow(known, &unverified)?;
    let header = &unverified.header;
    let passphrase_key = kdf(
        prepared(passphrase).as_bytes(),
        &header.params,
        &header.salt,
    )?;
    let vault_key = unwrap_vault_key(&passphrase_key, &header.vault_id, &header.passphrase_wrap);
    open(unverified, vault_key)
}

/// Opens a vault with the recovery key as the person typed it. It needs no Argon2id: the key is random. A typing
/// mistake is `RecoveryKeyInvalid`, the recovery key of another vault `WrongPassphraseOrTampered`.
pub fn unlock_with_recovery(
    header_bytes: &[u8],
    recovery_key: &str,
    known: Option<&KnownVault>,
    platform: Platform,
) -> Result<UnlockedVault, VaultError> {
    on_wiped_stack(|| {
        let unverified = UnverifiedHeader::read(header_bytes, platform.m_cost_cap_kib())?;
        allow(known, &unverified)?;
        let header = &unverified.header;
        let wrapping_key = recovery_wrapping_key(&from_text(recovery_key)?);
        let vault_key = unwrap_vault_key(&wrapping_key, &header.vault_id, &header.recovery_wrap);
        open(unverified, vault_key)
    })
}

/// Closes a vault: its key and its name are wiped, as when it is dropped. A [`FileEncryptor`](crate::FileEncryptor)
/// or [`FileDecryptor`](crate::FileDecryptor) that is still open keeps the key of its one file, so drop those too. On
/// WebAssembly nothing can promise that memory is wiped: the page also ends the Worker.
///
/// ```
/// fn close(vault: vault_core::UnlockedVault) {
///     let known = vault.known();
///     vault_core::lock(vault);
///     assert!(known.generation() > 0);
/// }
/// ```
///
/// A locked vault cannot be used:
///
/// ```compile_fail,E0382
/// fn close(vault: vault_core::UnlockedVault) {
///     vault_core::lock(vault);
///     assert!(vault.known().generation() > 0);
/// }
/// ```
pub fn lock(vault: UnlockedVault) {
    drop(vault);
}

pub(crate) fn allow(
    known: Option<&KnownVault>,
    offered: &UnverifiedHeader,
) -> Result<(), VaultError> {
    known.map_or(Ok(()), |known| known.allows(&offered.known()))
}

fn open(unverified: UnverifiedHeader, vault_key: Option<Key>) -> Result<UnlockedVault, VaultError> {
    let key = vault_key.ok_or(VaultError::WrongPassphraseOrTampered)?;
    let known = unverified.known();
    let header = unverified.verify(&key)?;
    Ok(UnlockedVault {
        name: header.open_name(&key)?,
        known,
        key,
    })
}
