//! Client-side cryptography of the end-to-end encrypted vault (component 19, v1.2). A pure library: no
//! sunnycloud crate, no I/O, no network, no logging and no global state; randomness is injected through
//! [`RandomSource`]. The same code builds natively, for `wasm32-unknown-unknown` and through UniFFI.
#![no_std]

extern crate alloc;
// The browser and phone exports and the test harness need std; the core stays no_std.
#[cfg(any(test, feature = "session"))]
extern crate std;

pub mod constants;
#[cfg(feature = "passphrase-policy")]
mod create;
mod error;
mod file;
mod header;
mod kdf;
mod known;
mod name;
#[cfg(feature = "os-rng")]
mod os_random;
#[cfg(feature = "passphrase-policy")]
mod passphrase;
#[cfg(feature = "uniffi")]
mod phone;
mod prepare;
mod random;
mod recovery;
mod secret;
#[cfg(feature = "session")]
mod session;
mod unlock;
#[cfg(feature = "wasm")]
mod web;

#[cfg(feature = "passphrase-policy")]
pub use create::{
    NewRecoveryKey, NewVault, RewrappedHeader, create_vault, new_recovery_key, rewrap_header,
};
pub use error::{ParamField, VaultError};
pub use file::{FileDecryptor, FileEncryptor, FileEnvelope, FileId, begin_decrypt, begin_encrypt};
pub use kdf::{KdfParams, Platform};
pub use known::KnownVault;
pub use name::{EntryKind, OpenedName, open_name, seal_name};
#[cfg(feature = "os-rng")]
pub use os_random::OsRandom;
#[cfg(feature = "passphrase-policy")]
pub use passphrase::{check_passphrase, generate_passphrase};
pub use random::RandomSource;
#[cfg(feature = "session")]
pub use session::{FileStream, Session};
pub use unlock::{UnlockedVault, lock, unlock, unlock_with_recovery};

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("vault_core");

#[cfg(test)]
mod tests;
