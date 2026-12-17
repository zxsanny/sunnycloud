//! `mobile_backup`: the one Rust library of the Android and iOS backup apps (ADR-013), on top of `sync-core`.
//! It owns the checkpoint database (17 §4) and is its only writer, and the backup loop (`Backup::run_backup`); the
//! UniFFI object `BackupCore` (server check, sign-in, runs, status) with the typed errors of the wire table.

mod api;
mod backup;
mod backup_core;
mod checkpoint;
mod config;
mod error;
#[cfg(feature = "uniffi")]
mod ffi;
mod log;
mod outcome;
mod server;
mod session;
mod source;
mod status;
mod trust;

pub use api::{BackupApi, SessionApi};
pub use backup::Backup;
pub use backup_core::{BackupCore, SignedIn, is_valid_device_label};
pub use checkpoint::{CheckpointDb, DbError, SCHEMA_VERSION, SqliteCheckpointStore};
pub use config::AndroidConfig;
pub use error::BackupError;
#[cfg(feature = "uniffi")]
pub use ffi::{AssetSourceError, ForeignAssetSource, ForeignOpened};
pub use log::{LogError, diagnostics, init_logging, log_subscriber};
pub use outcome::{
    BackupOutcome, NetworkPolicy, NetworkState, PauseReason, RunContext, RunError, SkipReason,
    Trigger,
};
pub use server::{Connector, HttpConnector};
pub use session::{SessionStore, SessionStoreError, StoredSession};
pub use source::{
    AccessLevel, AssetDescriptor, AssetSource, ChangeToken, OpenError, OpenedAsset, ReadableFd,
    SourceError,
};
pub use status::{BackupStatus, LastError, SkippedCounts, StorageUse};
pub use trust::{ServerCheck, ServerTrust, TrustError, TrustStore};

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// The crate version, the one export the host calls to prove the library loaded.
#[cfg_attr(feature = "uniffi", uniffi::export)]
pub fn library_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}
