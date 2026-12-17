//! `PhoneVault`, the one object the app's vault screen holds. Between two calls it keeps the open vault and nothing else:
//! the passphrase is used once, the recovery key is returned once, and `lock` wipes every key at once, also under a
//! file that is being encrypted or saved.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mobile_backup::BackupCore;
use sync_core::{DownloadSink, FileSource, ProgressSink};
use sync_core_proto::{NodeKind, RevisionRef};
use tracing::{error, warn};
use uuid::Uuid;
use vault_core::{
    EntryKind, FileId, KdfParams, KnownVault, OsRandom, Platform, Session, UnlockedVault,
    VaultError,
};
use zeroize::Zeroizing;

use crate::error::{PhoneVaultError, of_name, of_opening, of_storage};
use crate::known::KnownRecords;
use crate::names::{self, VaultEntry, allowed, is_taken, kind_of};
use crate::scratch::Scratch;
use crate::server::{AccountKey, Accounts, SealedFile, ServedVault, VaultServer};
use crate::transfer::{self, Ended, Half, Target};

const PLATFORM: Platform = Platform::WebOrMobile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum VaultState {
    /// The account has no vault yet. A file in a new one can have up to `max_file_bytes`.
    None {
        max_file_bytes: u64,
    },
    Locked,
    /// `root` is the vault's own folder.
    Open {
        root: Uuid,
    },
}

/// What opens a vault.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    Passphrase,
    RecoveryKey,
}

struct Opened {
    account: AccountKey,
    session: Session,
    root: Uuid,
    max_file_bytes: u64,
}

#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
pub struct PhoneVault {
    accounts: Arc<dyn Accounts>,
    known: KnownRecords,
    scratch: Arc<Scratch>,
    open: Mutex<Option<Arc<Opened>>>,
    /// How often the vault was locked: an opening that began before the last lock does not open it.
    locks: AtomicU64,
    /// Held while a vault is made or opened: each takes 64 MiB and a second of the processor.
    opening: tokio::sync::Mutex<()>,
}

impl PhoneVault {
    /// `new` with the server given, for the tests without one.
    pub fn with_accounts(accounts: Arc<dyn Accounts>, directory: &Path) -> Arc<Self> {
        Arc::new(Self {
            accounts,
            known: KnownRecords::new(directory),
            scratch: Arc::new(Scratch::new(directory)),
            open: Mutex::new(None),
            locks: AtomicU64::new(0),
            opening: tokio::sync::Mutex::new(()),
        })
    }

    fn slot(&self) -> MutexGuard<'_, Option<Arc<Opened>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The open vault and the server of its account. After a sign-out, or with another account signed in, it is locked.
    async fn opened(&self) -> Result<(Arc<Opened>, Arc<dyn VaultServer>), PhoneVaultError> {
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
        Ok((opened, server))
    }

    /// Keeps `vault` open. `false` when the person locked it while it was being opened: it is then wiped.
    fn keep(
        &self,
        vault: UnlockedVault,
        account: AccountKey,
        root: Uuid,
        max_file_bytes: u64,
        locks: u64,
    ) -> bool {
        let mut slot = self.slot();
        if self.locks.load(Ordering::Acquire) != locks {
            return false;
        }
        *slot = Some(Arc::new(Opened {
            account,
            session: Session::new(vault),
            root,
            max_file_bytes,
        }));
        true
    }

    async fn open_with(&self, secret: String, by: By) -> Result<Uuid, PhoneVaultError> {
        let secret = Zeroizing::new(secret);
        let locks = self.locks.load(Ordering::Acquire);
        let _turn = self.opening.lock().await;
        let server = self.accounts.server().await?;
        let ServedVault { id, root } =
            server.find_vault().await?.ok_or(PhoneVaultError::NoVault)?;
        let max_file_bytes = server.max_file_bytes().await?;
        let header = server.header(id).await?;
        let known = self.known.read(server.account());
        let known = known.map_err(|error| of_storage(&error))?;
        let before = known.clone();
        let opened = blocking(move || {
            let known = known.as_deref().map(KnownVault::from_bytes).transpose()?;
            match by {
                By::Passphrase => vault_core::unlock(&header, &secret, known.as_ref(), PLATFORM),
                By::RecoveryKey => {
                    vault_core::unlock_with_recovery(&header, &secret, known.as_ref(), PLATFORM)
                }
            }
        })
        .await?;
        let vault = match opened {
            Ok(vault) => vault,
            Err(VaultError::WrongPassphraseOrTampered) => {
                // It changes nothing for the person whether the server heard of it.
                if let Err(error) = server.report_unlock_failure(id).await {
                    warn!(%error, "a wrong passphrase could not be reported");
                }
                return Err(match by {
                    By::Passphrase => PhoneVaultError::WrongPassphrase,
                    By::RecoveryKey => PhoneVaultError::WrongRecoveryKey,
                });
            }
            Err(error) => return Err(of_opening(error)),
        };
        // Mostly unchanged: a vault still opens on a phone with no space left.
        let record = vault.known().to_bytes();
        if before.as_deref() != Some(&record[..]) {
            let stored = self.known.store(server.account(), &record);
            stored.map_err(|error| of_storage(&error))?;
        }
        let account = server.account().clone();
        if !self.keep(vault, account, root, max_file_bytes, locks) {
            return Err(PhoneVaultError::Locked);
        }
        Ok(root)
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
        let (opened, server) = self.opened().await?;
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

    pub async fn state(&self) -> Result<VaultState, PhoneVaultError> {
        match self.opened().await {
            Ok((opened, _)) => return Ok(VaultState::Open { root: opened.root }),
            Err(PhoneVaultError::Locked) => {}
            Err(error) => return Err(error),
        }
        let server = self.accounts.server().await?;
        if server.find_vault().await?.is_some() {
            return Ok(VaultState::Locked);
        }
        let max_file_bytes = server.max_file_bytes().await?;
        Ok(VaultState::None { max_file_bytes })
    }

    /// Makes the account's vault and leaves it open, unless it was locked meanwhile. The answer is the recovery key: it
    /// is shown once and kept nowhere.
    pub async fn create(
        &self,
        passphrase: String,
        name: String,
    ) -> Result<String, PhoneVaultError> {
        let passphrase = Zeroizing::new(passphrase);
        let locks = self.locks.load(Ordering::Acquire);
        let _turn = self.opening.lock().await;
        let server = self.accounts.server().await?;
        if server.find_vault().await?.is_some() {
            return Err(PhoneVaultError::VaultExists);
        }
        let max_file_bytes = server.max_file_bytes().await?;
        // The vault's own folder stands among the ordinary files, so its name is checked by the server.
        let folder_name = name.clone();
        let made = blocking(move || {
            vault_core::create_vault(&passphrase, &name, KdfParams::default(), &mut OsRandom)
        });
        let made = made.await?.map_err(of_opening)?;

        let account = server.account().clone();
        let root = server.create_folder(account.root, folder_name).await?;
        let mut stored = server.create_vault(root, made.header_bytes).await.map(drop);
        if stored == Err(PhoneVaultError::ServerUnreachable) {
            // Only the answer may be lost. The vault is then there, and nobody has seen its recovery key yet.
            let vault = server.find_vault().await?;
            if vault.is_some_and(|vault| vault.root == root) {
                stored = Ok(());
            }
        }
        if let Err(error) = stored {
            if let Err(left) = server.delete(root, None).await {
                warn!(error = %left, "the folder of a vault that was not made is left");
            }
            return Err(error);
        }
        // The vault is there, and only this answer has its recovery key: nothing may fail from here on. A record that
        // was not written is written when the vault is opened next, and a vault locked meanwhile stays locked.
        if let Err(error) = self.known.store(&account, &made.vault.known().to_bytes()) {
            warn!(%error, "the new vault could not be remembered");
        }
        self.keep(made.vault, account, root, max_file_bytes, locks);
        Ok(made.recovery_key.to_string())
    }

    /// Opens the vault and answers its folder. A wrong passphrase opens nothing and is reported to the server, without
    /// what was typed.
    pub async fn unlock(&self, passphrase: String) -> Result<Uuid, PhoneVaultError> {
        self.open_with(passphrase, By::Passphrase).await
    }

    pub async fn unlock_with_recovery(
        &self,
        recovery_key: String,
    ) -> Result<Uuid, PhoneVaultError> {
        self.open_with(recovery_key, By::RecoveryKey).await
    }

    /// After `NotTheKnownVault`, when the person says that the vault is a new one or that the server was restored from a
    /// backup: the next `unlock` takes the vault that the server offers.
    pub async fn forget_known_vault(&self) -> Result<(), PhoneVaultError> {
        let server = self.accounts.server().await?;
        self.known
            .forget(server.account())
            .map_err(|error| of_storage(&error))
    }

    /// The rows of a folder of the vault, by name. A row without a name was changed or damaged on the server.
    pub async fn list(&self, folder: Uuid) -> Result<Vec<VaultEntry>, PhoneVaultError> {
        let (opened, server) = self.opened().await?;
        Self::read(&opened, &*server, folder).await
    }

    pub async fn create_folder(&self, parent: Uuid, name: String) -> Result<Uuid, PhoneVaultError> {
        let (opened, server) = self.opened().await?;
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
        let (opened, server) = self.opened().await?;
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
        let (_, server) = self.opened().await?;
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
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, PhoneVaultError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|failure| match failure.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            Err(_) => PhoneVaultError::Failed,
        })
}
