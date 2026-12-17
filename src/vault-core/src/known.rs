//! What a device remembers of a vault it has opened (`vault_format.md`, Known vault record; owner decision D53). A
//! vault's header comes from an untrusted server, and without a memory of its own a device would open whatever header
//! its passphrase fits.

use crate::VaultError;
use crate::constants::KNOWN_VAULT_LEN;
use crate::header::{VaultId, take};
use crate::secret::MAC_LEN;

/// Names one exact header: the vault's id, the header's counter and its seal. Public data, no secret. The app keeps
/// it per server address and account after every opened vault and every passphrase change that the server accepted,
/// never replaces a newer one by an older one, and passes it to the next [`unlock`](crate::unlock).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownVault {
    pub(crate) vault_id: VaultId,
    pub(crate) generation: u64,
    pub(crate) seal: [u8; MAC_LEN],
}

impl KnownVault {
    /// The counter of the header: 1 for a new vault, one more after every passphrase change.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn to_bytes(&self) -> [u8; KNOWN_VAULT_LEN] {
        let mut bytes = [0; KNOWN_VAULT_LEN];
        let (id, rest) = bytes.split_at_mut(self.vault_id.len());
        let (generation, seal) = rest.split_at_mut(size_of::<u64>());
        id.copy_from_slice(&self.vault_id);
        generation.copy_from_slice(&self.generation.to_be_bytes());
        seal.copy_from_slice(&self.seal);
        bytes
    }

    /// Reads back what [`to_bytes`](Self::to_bytes) gave. Bytes of another length are `NotTheKnownVault`: a record
    /// that cannot be read must not count as "never seen".
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, VaultError> {
        if bytes.len() != KNOWN_VAULT_LEN {
            return Err(VaultError::NotTheKnownVault);
        }
        let mut rest = bytes;
        Ok(Self {
            vault_id: take(&mut rest)?,
            generation: u64::from_be_bytes(take(&mut rest)?),
            seal: take(&mut rest)?,
        })
    }

    /// Whether a device that knows `self` may open the header `offered`: the same vault, and the same header or a
    /// newer one.
    pub(crate) fn allows(&self, offered: &Self) -> Result<(), VaultError> {
        if offered.vault_id != self.vault_id {
            return Err(VaultError::NotTheKnownVault);
        }
        if offered.generation < self.generation {
            return Err(VaultError::HeaderRolledBack {
                seen: offered.generation,
                pinned: self.generation,
            });
        }
        if offered.generation == self.generation && offered.seal != self.seal {
            return Err(VaultError::NotTheKnownVault);
        }
        Ok(())
    }
}
