//! 21 data_server (ADR-019): optional data servers that keep verified copies of every stored file. The ports
//! it implements are declared in `contracts::data_server`; the rules arrive with tasks AZ-4511 to AZ-4521.
//! It imports `contracts` and helpers only, and no component imports it (ADR-015).
//!
//! Key delivery (AZ-4540, D11, D19 to D21): [`MainKeyDelivery`] is the main server's `KeyDelivery` (the bundle 04
//! seals with 21's extra bytes, its confirmation that makes the bundle's replication password live, and the rotation
//! gate), [`check_current_key`] is the gate at the main server's start, and [`KeyBundleReceiver`] installs a bundle
//! on a data server and switches its replication password on "live". [`scram_verifier`] makes the SCRAM-SHA-256
//! verifier the main server stores while a password waits. Statements: `delivery/key_repo.rs`.
//!
//! Contracts: `_docs/02_document/contracts/21_data_server/`.

mod delivery;
mod extra;
mod fault;
mod receiver;
mod scram;
mod start_check;

pub use delivery::MainKeyDelivery;
pub use receiver::{KeyBundleReceiver, ReceivedBundle};
pub use scram::{ScramFailure, verifier as scram_verifier};
pub use start_check::{MissingKey, OVERRIDE_COMMAND, RotationGateError, check_current_key};
