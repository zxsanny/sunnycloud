//! What the phone does with a vault, over the real vault core and a server in memory. The real server is the pipeline
//! test of the vault (AZ-3675).

mod files;
mod opening;
mod server;

use std::sync::Arc;

use server::{HostFile, HostTarget, Phone, Progress, Shared};
use tempfile::TempDir;
use uuid::Uuid;

use crate::{PhoneVault, PhoneVaultError, VaultEntry};

pub(crate) const PASSPHRASE: &str = "cactus ripple harbor unwind tidal mosaic";

/// A phone with an app folder of its own, and its server.
struct Device {
    vault: Arc<PhoneVault>,
    server: Shared,
    phone: Arc<Phone>,
    directory: TempDir,
}

impl Device {
    fn new() -> Self {
        let (phone, server) = Phone::new();
        let directory = tempfile::tempdir().unwrap();
        Self {
            vault: PhoneVault::with_accounts(Arc::clone(&phone) as _, directory.path()),
            server,
            phone,
            directory,
        }
    }

    /// With a vault, open. Answers the recovery key and the vault's folder.
    async fn with_vault() -> (Self, String, Uuid) {
        let device = Self::new();
        let recovery_key = device.create().await.unwrap();
        let root = device.server.lock().unwrap().vault.as_ref().unwrap().0.root;
        (device, recovery_key, root)
    }

    async fn create(&self) -> Result<String, PhoneVaultError> {
        let name = "Vault".to_owned();
        self.vault.create(PASSPHRASE.to_owned(), name).await
    }

    async fn unlock(&self) -> Result<Uuid, PhoneVaultError> {
        self.vault.unlock(PASSPHRASE.to_owned()).await
    }

    /// The app after Android ended it: the files stay, the memory does not.
    fn restarted(&mut self) {
        self.vault = PhoneVault::with_accounts(Arc::clone(&self.phone) as _, self.directory.path());
    }

    async fn add(&self, folder: Uuid, name: &str, content: &[u8]) -> Result<(), PhoneVaultError> {
        let file = Arc::new(HostFile(content.to_vec()));
        let progress = Arc::new(Progress::default());
        self.vault
            .add(folder, name.to_owned(), file, progress)
            .await
    }

    async fn names(&self, folder: Uuid) -> Vec<Option<String>> {
        let entries = self.vault.list(folder).await.unwrap();
        entries.into_iter().map(|entry| entry.name).collect()
    }

    async fn entry(&self, folder: Uuid, name: &str) -> VaultEntry {
        let entries = self.vault.list(folder).await.unwrap();
        let mut found = entries.into_iter();
        found
            .find(|entry| entry.name.as_deref() == Some(name))
            .unwrap()
    }

    async fn save(&self, entry: VaultEntry) -> (Result<(), PhoneVaultError>, Arc<HostTarget>) {
        let target = Arc::new(HostTarget::default());
        let progress = Arc::new(Progress::default());
        let saved = self.vault.save(entry, Arc::clone(&target) as _, progress);
        (saved.await, target)
    }

    /// The working files of the app.
    fn working_files(&self) -> usize {
        std::fs::read_dir(self.directory.path().join("working")).map_or(0, Iterator::count)
    }
}
