//! The calls of `PhoneVault` that take an object of the host, for Kotlin and Swift.

use std::sync::Arc;

use sync_core::{Foreign, ForeignDownloadSink, ForeignFileSource, ProgressSink};
use uuid::Uuid;

use crate::error::PhoneVaultError;
use crate::names::VaultEntry;
use crate::phone_vault::PhoneVault;

uniffi::use_remote_type!(sync_core_proto::Uuid);

#[uniffi::export(async_runtime = "tokio")]
impl PhoneVault {
    /// `add` for a foreign host.
    pub async fn add_file(
        &self,
        folder: Uuid,
        name: String,
        content: Arc<dyn ForeignFileSource>,
        progress: Arc<dyn ProgressSink>,
    ) -> Result<(), PhoneVaultError> {
        self.add(folder, name, Arc::new(Foreign(content)), progress)
            .await
    }

    /// `save` for a foreign host.
    pub async fn save_file(
        &self,
        entry: VaultEntry,
        target: Arc<dyn ForeignDownloadSink>,
        progress: Arc<dyn ProgressSink>,
    ) -> Result<(), PhoneVaultError> {
        self.save(entry, Arc::new(Foreign(target)), progress).await
    }
}
