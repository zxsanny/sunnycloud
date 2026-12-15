use alloc::vec::Vec;

use argon2::{Algorithm, Argon2, Block, Params, Version};
use zeroize::Zeroizing;

use crate::constants::{
    DEFAULT_KDF_M_COST_KIB, DEFAULT_KDF_P_COST, DEFAULT_KDF_T_COST, KDF_M_COST_MIN_KIB,
    KDF_M_COST_NATIVE_CAP_KIB, KDF_M_COST_SHARED_CAP_KIB, KDF_P_COST, KDF_T_COST_MAX,
    KDF_T_COST_MIN,
};
use crate::secret::{KEY_LEN, Key};
use crate::{ParamField, VaultError};

pub(crate) const SALT_LEN: usize = 16;

/// The Argon2id costs of a vault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_cost_kib: DEFAULT_KDF_M_COST_KIB,
            t_cost: DEFAULT_KDF_T_COST,
            p_cost: DEFAULT_KDF_P_COST,
        }
    }
}

impl KdfParams {
    /// The one bounds check (AC-61). The costs of a header come from an untrusted server, so this runs before any
    /// derivation and before any memory is taken.
    pub(crate) fn check(&self, m_cost_cap_kib: u32) -> Result<(), VaultError> {
        let field = if !(KDF_M_COST_MIN_KIB..=m_cost_cap_kib).contains(&self.m_cost_kib) {
            ParamField::MCost
        } else if !(KDF_T_COST_MIN..=KDF_T_COST_MAX).contains(&self.t_cost) {
            ParamField::TCost
        } else if self.p_cost != KDF_P_COST {
            ParamField::PCost
        } else {
            return Ok(());
        };
        Err(VaultError::ParamsOutOfBounds { field })
    }
}

/// Where a vault is opened; it decides how much Argon2id memory a header may ask for (owner decision D48). The
/// caller names it: the target and the features cannot tell, because CI runs the mobile build on a desktop JVM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Native,
    /// A browser or a phone.
    WebOrMobile,
}

impl Platform {
    pub(crate) const fn m_cost_cap_kib(self) -> u32 {
        match self {
            Platform::Native => KDF_M_COST_NATIVE_CAP_KIB,
            Platform::WebOrMobile => KDF_M_COST_SHARED_CAP_KIB,
        }
    }
}

/// The key derivation as the operations call it. The product passes [`argon2id`]; tests pass one that counts its
/// calls.
pub(crate) type Kdf<'a> =
    &'a mut dyn FnMut(&[u8], &KdfParams, &[u8; SALT_LEN]) -> Result<Key, VaultError>;

/// Argon2id v0x13 with 32 bytes of output. `params` went through [`KdfParams::check`]. The memory is wiped
/// afterwards: its last blocks give the key.
pub(crate) fn argon2id(
    passphrase: &[u8],
    params: &KdfParams,
    salt: &[u8; SALT_LEN],
) -> Result<Key, VaultError> {
    let costs = Params::new(
        params.m_cost_kib,
        params.t_cost,
        params.p_cost,
        Some(KEY_LEN),
    )
    .map_err(|_| VaultError::ParamsOutOfBounds {
        field: ParamField::MCost,
    })?;
    let mut memory = Vec::new();
    memory
        .try_reserve_exact(costs.block_count())
        .map_err(|_| VaultError::OutOfMemory)?;
    memory.resize(costs.block_count(), Block::new());
    let mut memory = Zeroizing::new(memory);
    let mut key = Key::zeroed();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, costs)
        .hash_password_into_with_memory(passphrase, salt, key.bytes_mut(), memory.as_mut_slice())
        // Salt and output have fixed valid lengths; what is left is a passphrase above Argon2's 4 GiB.
        .map_err(|_| VaultError::TooLarge {
            limit: argon2::MAX_PWD_LEN as u64,
        })?;
    Ok(key)
}
