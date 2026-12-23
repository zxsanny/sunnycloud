//! `PhoneVault`, the one object the app's vault screen holds. Between two calls it keeps the open vault and nothing else:
//! the passphrase is used once, the recovery key is returned once, and `lock` wipes every key at once, also under a
//! file that is being encrypted or saved.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mobile_backup::BackupCore;
use sync_core::{DownloadSink, FileSource, ProgressSink};
use sync_core_proto::{NodeKind, RevisionRef};
use tracing::error;
use uuid::Uuid;
use vault_core::{EntryKind, FileId, OsRandom, Session};

use crate::error::{PhoneVaultError, of_name, of_storage};
use crate::names::{self, VaultEntry, allowed, is_taken, kind_of};
use crate::opening::ChangedHeader;
use crate::scratch::Scratch;
use crate::server::{AccountKey, Accounts, ListedVault, SealedFile, VaultServer};
use crate::transfer::{self, Ended, Half, Target};

pub(crate) struct Opened {
    pub(crate) account: AccountKey,
    pub(crate) session: Session,
    pub(crate) vault: ListedVault,
    pub(crate) max_file_bytes: u64,
}

#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct PhoneVault {
    pub(crate) accounts: Arc<dyn Accounts>,
    pub(crate) directory: PathBuf,
    scratch: Arc<Scratch>,
    open: Mutex<Option<Arc<Opened>>>,
    /// How often the vault was locked: an opening that began before the last lock does not open it.
    pub(crate) locks: AtomicU64,
    /// Held while a vault is made or opened: each takes 64 MiB and a second of the processor.
    pub(crate) opening: tokio::sync::Mutex<()>,
    /// The header that was refused last, until the person says that it is expected.
    pub(crate) changed: Mutex<ChangedHeader>,
}

impl PhoneVault {
    /// `new` with the server given, for the tests without one.
    pub fn with_accounts(accounts: Arc<dyn Accounts>, directory: &Path) -> Arc<Self> {
        Arc::new(Self {
            accounts,
            directory: directory.to_owned(),
            scratch: Arc::new(Scratch::new(directory)),
            open: Mutex::new(None),
            locks: AtomicU64::new(0),
            opening: tokio::sync::Mutex::new(()),
            changed: Mutex::default(),
        })
    }

    pub(crate) fn slot(&self) -> MutexGuard<'_, Option<Arc<Opened>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The open vault and the server with its files. After a sign-out, or with another account signed in, it is locked.
    pub(crate) async fn opened(
        &self,
    ) -> Result<(Arc<Opened>, Arc<dyn VaultServer>), PhoneVaultError> {
        let opened = self.slot().clone().ok_or(PhoneVaultError::Locked)?;
        let server = self.accounts.server().await.inspect_err(|error| {
            if *error == PhoneVaultError::NotSignedIn {
                self.lock();
            }
        })?;
        if *server.account() != opened.account {
            self.lock();
            return Err(PhoneVaultError::Locked);
        }
        let server = match opened.vault.share() {
            Some(share) => server.within_share(share),
            None => server,
        };
        Ok((opened, server))
    }

    /// `opened` for a call that changes the vault.
    async fn opened_to_change(
        &self,
    ) -> Result<(Arc<Opened>, Arc<dyn VaultServer>), PhoneVaultError> {
        let (opened, server) = self.opened().await?;
        if opened.vault.read_only {
            return Err(PhoneVaultError::ReadOnly);
        }
        Ok((opened, server))
    }

    /// The folder as it is now, to see whether a name is free.
    async fn read(
        opened: &Opened,
        server: &dyn VaultServer,
        folder: Uuid,
    ) -> Result<Vec<VaultEntry>, PhoneVaultError> {
        names::entries(&opened.session, folder, server.list(folder).await?)
    }

    /// Puts a file into the vault: encrypted here, then sent like any other file.
    pub async fn add(
        &self,
        folder: Uuid,
        name: String,
        content: Arc<dyn FileSource>,
        progress: Arc<dyn ProgressSink>,
    ) -> Result<(), PhoneVaultError> {
        let (opened, server) = self.opened_to_change().await?;
        allowed(&name)?;
        if is_taken(&Self::read(&opened, &*server, folder).await?, &name, None) {
            return Err(PhoneVaultError::NameTaken);
        }
        let file_id = FileId::new(&mut OsRandom).map_err(of_name)?;
        let sealed_name = opened
            .session
            .with(|vault| vault_core::seal_name(vault, &name, Some(&file_id), &mut OsRandom))
            .map_err(of_name)?;

        let ended = Ended::new();
        let (flag, first) = (ended.flag(), Half::first(&progress));
        let (vault, scratch) = (Arc::clone(&opened), Arc::clone(&self.scratch));
        let encrypted = blocking(move || {
            let (session, limit) = (&vault.session, vault.max_file_bytes);
            transfer::encrypt(
                session, &file_id, &*content, limit, &scratch, &*first, &flag,
            )
        })
        .await??;

        let client_meta = serde_json::from_str(&encrypted.envelope).map_err(|_| {
            error!("the vault core wrote an envelope that is not JSON");
            PhoneVaultError::Failed
        })?;
        let file = SealedFile {
            parent: folder,
            name: sealed_name,
            content: Arc::new(encrypted.file),
            client_meta,
        };
        server.upload(file, Half::second(&progress)).await
    }

    /// Saves a file outside the vault. `target` gets nothing before the whole file has been fetched and checked, and
    /// hears once how it ended.
    pub async fn save(
        &self,
        entry: VaultEntry,
        target: Arc<dyn DownloadSink>,
        progress: Arc<dyn ProgressSink>,
    ) -> Result<(), PhoneVaultError> {
        let target = Target::new(target);
        let (opened, server) = self.opened().await?;
        let revision = entry.revision.ok_or(PhoneVaultError::NotFound)?;
        let file_id = opened
            .session
            .with(|vault| vault_core::open_name(vault, &entry.listed, EntryKind::File))
            .map_err(of_name)?
            .file_id
            .ok_or(PhoneVaultError::FileDamaged)?;
        let view = server.revision(revision).await?;
        let envelope = view.client_meta.clone().unwrap_or_default().to_string();

        let scratch = self.scratch.file().map_err(|error| of_storage(&error))?;
        let fetched = Arc::new(scratch);
        let sink = Arc::new(Counted {
            file: Arc::clone(&fetched),
            size: view.size,
            progress: Half::first(&progress),
        });
        let reference = RevisionRef {
            revision_id: view.revision_id,
            node_id: entry.node_id,
            content_hash: view.content_hash,
            client_meta: view.client_meta,
        };
        server.download(reference, sink).await?;

        let ended = Ended::new();
        let (flag, second) = (ended.flag(), Half::second(&progress));
        blocking(move || {
            let session = &opened.session;
            transfer::decrypt(
                session, &file_id, &envelope, &fetched, target, &*second, &flag,
            )
        })
        .await?
    }
}

/// A download into a working file that counts what has arrived.
struct Counted {
    file: Arc<crate::scratch::ScratchFile>,
    size: u64,
    progress: Arc<Half>,
}

impl DownloadSink for Counted {
    fn write_verified(&self, offset: u64, bytes: bytes::Bytes) -> std::io::Result<()> {
        self.file.write_at(&bytes, offset)?;
        self.progress
            .on_progress(offset + bytes.len() as u64, self.size);
        Ok(())
    }

    fn finish(&self, _verified: bool) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg_attr(feature = "uniffi", uniffi::export(async_runtime = "tokio"))]
impl PhoneVault {
    /// `directory` is a folder of the app that no backup of the phone takes along and no other app can read.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(core: Arc<BackupCore>, directory: String) -> Arc<Self> {
        Self::with_accounts(Arc::new(core), &PathBuf::from(directory))
    }

    /// The rows of a folder of the vault, by name. A row without a name was changed or damaged on the server.
    pub async fn list(&self, folder: Uuid) -> Result<Vec<VaultEntry>, PhoneVaultError> {
        let (opened, server) = self.opened().await?;
        Self::read(&opened, &*server, folder).await
    }

    pub async fn create_folder(&self, parent: Uuid, name: String) -> Result<Uuid, PhoneVaultError> {
        let (opened, server) = self.opened_to_change().await?;
        allowed(&name)?;
        if is_taken(&Self::read(&opened, &*server, parent).await?, &name, None) {
            return Err(PhoneVaultError::NameTaken);
        }
        let sealed = opened
            .session
            .with(|vault| vault_core::seal_name(vault, &name, None, &mut OsRandom))
            .map_err(of_name)?;
        server.create_folder(parent, sealed).await
    }

    /// A file keeps its id, which is in its name: without it its content cannot be opened.
    pub async fn rename(&self, entry: VaultEntry, name: String) -> Result<(), PhoneVaultError> {
        let (opened, server) = self.opened_to_change().await?;
        allowed(&name)?;
        let listed = Self::read(&opened, &*server, entry.parent).await?;
        if is_taken(&listed, &name, Some(entry.node_id)) {
            return Err(PhoneVaultError::NameTaken);
        }
        let sealed = opened
            .session
            .with(|vault| {
                let before = vault_core::open_name(vault, &entry.listed, kind_of(entry.kind))?;
                vault_core::seal_name(vault, &name, before.file_id.as_ref(), &mut OsRandom)
            })
            .map_err(of_name)?;
        server.rename(entry.node_id, entry.parent, sealed).await
    }

    /// Also for an entry whose name cannot be read. `ChangedMeanwhile` when another device changed the file since.
    pub async fn delete(&self, entry: VaultEntry) -> Result<(), PhoneVaultError> {
        let (_, server) = self.opened_to_change().await?;
        let revision = match entry.kind {
            NodeKind::File => entry.revision,
            NodeKind::Folder => None,
        };
        server.delete(entry.node_id, revision).await
    }

    /// Wipes every key. Files that are being encrypted or saved end with `Locked`; locking twice is fine.
    pub fn lock(&self) {
        let mut slot = self.slot();
        self.locks.fetch_add(1, Ordering::AcqRel);
        if let Some(opened) = slot.take() {
            opened.session.lock();
        }
    }
}

/// Runs `work`, which uses the processor or the disk for long, away from the app's calls.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, PhoneVaultError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|failure| match failure.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            Err(_) => PhoneVaultError::Failed,
        })
}
