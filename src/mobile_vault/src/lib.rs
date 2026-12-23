//! `mobile_vault` (v1.2): the encrypted vault on a phone. It joins the vault core, which holds the keys, with the
//! transfers of `sync-core` and the sign-in of `mobile_backup`. Everything is encrypted before it is sent and checked
//! before it is saved; the server, the app's files and the logs never hold a key, a passphrase or readable content.
//!
//! The crate is also the app's one library from v1.2 on. The app of v1.0 and v1.1 is built from `mobile_backup`.

mod error;
#[cfg(feature = "uniffi")]
mod ffi;
mod known;
mod names;
mod opening;
mod phone_vault;
mod scratch;
mod server;
mod transfer;

pub use error::PhoneVaultError;
pub use names::VaultEntry;
pub use opening::VaultState;
pub use phone_vault::PhoneVault;
pub use server::{
    AccountKey, Accounts, ListedVault, OfferedHeader, SealedFile, VaultItem, VaultServer,
};

// The other crates of the library: their exports are part of it.
pub use mobile_backup;
pub use vault_core;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

#[cfg(test)]
mod tests;
