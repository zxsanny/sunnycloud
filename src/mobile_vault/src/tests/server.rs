//! A server in memory that holds what a real one would, and that can be made to misbehave. It sees sealed names and
//! encrypted content only, as the tests check.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use bytes::Bytes;
use serde_json::Value;
use sync_core::{BoxFuture, DownloadSink, FileIdentity, FileSource, ProgressSink};
use sync_core_proto::{BLOCK_SIZE, NodeKind, RevisionRef, RevisionView};
use uuid::Uuid;

use crate::error::PhoneVaultError;
use crate::server::{
    AccountKey, Accounts, ListedVault, OfferedHeader, SealedFile, VaultItem, VaultServer,
};

#[derive(Clone)]
pub(super) struct Revision {
    pub(super) content: Vec<u8>,
    pub(super) client_meta: Value,
}

pub(super) struct State {
    pub(super) account: AccountKey,
    pub(super) signed_in: bool,
    /// Each vault as it is listed, and its header with the server's id of the vault.
    pub(super) vaults: Vec<(ListedVault, OfferedHeader)>,
    pub(super) items: BTreeMap<Uuid, (Uuid, VaultItem)>,
    pub(super) revisions: BTreeMap<Uuid, Revision>,
    /// The id that the next new vault gets.
    pub(super) next_vault: Option<Uuid>,
    /// The vault, or the share, of every reported failure.
    pub(super) reports: Vec<Uuid>,
    /// The share each call for a file or folder went through.
    pub(super) through: Vec<Option<Uuid>>,
    pub(super) limit: u64,
    /// The answer to the next `create_vault` is lost, with the vault made or not.
    pub(super) lose_answer: Option<bool>,
}

pub(super) struct Server {
    account: AccountKey,
    share: Option<Uuid>,
    state: Arc<Mutex<State>>,
    next: Arc<AtomicU64>,
}

pub(super) type Shared = Arc<Mutex<State>>;

pub(super) struct Phone {
    state: Shared,
    next: Arc<AtomicU64>,
}

pub(super) fn id(number: u64) -> Uuid {
    Uuid::from_u64_pair(number, number)
}

impl Phone {
    pub(super) fn new() -> (Arc<Self>, Shared) {
        let state = Arc::new(Mutex::new(State {
            account: AccountKey {
                server_url: "https://drive.example".to_owned(),
                root: id(1),
            },
            signed_in: true,
            vaults: Vec::new(),
            items: BTreeMap::new(),
            revisions: BTreeMap::new(),
            next_vault: None,
            reports: Vec::new(),
            through: Vec::new(),
            limit: 100 << 20,
            lose_answer: None,
        }));
        let phone = Self {
            state: Arc::clone(&state),
            next: Arc::new(AtomicU64::new(100)),
        };
        (Arc::new(phone), state)
    }
}

impl Accounts for Phone {
    fn server(&self) -> BoxFuture<'_, Result<Arc<dyn VaultServer>, PhoneVaultError>> {
        Box::pin(async move {
            let state = self.state.lock().unwrap();
            if !state.signed_in {
                return Err(PhoneVaultError::NotSignedIn);
            }
            Ok(Arc::new(Server {
                account: state.account.clone(),
                share: None,
                state: Arc::clone(&self.state),
                next: Arc::clone(&self.next),
            }) as Arc<dyn VaultServer>)
        })
    }
}

impl Server {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// The state for a call on a file or folder.
    fn files(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        state.through.push(self.share);
        state
    }

    fn id(&self) -> Uuid {
        id(self.next.fetch_add(1, Ordering::Relaxed))
    }
}

type Answer<'a, T> = BoxFuture<'a, Result<T, PhoneVaultError>>;

impl VaultServer for Server {
    fn account(&self) -> &AccountKey {
        &self.account
    }

    fn vaults(&self) -> Answer<'_, Vec<ListedVault>> {
        Box::pin(async move {
            let state = self.state();
            Ok(state
                .vaults
                .iter()
                .map(|(vault, _)| vault.clone())
                .collect())
        })
    }

    fn within_share(&self, share: Uuid) -> Arc<dyn VaultServer> {
        Arc::new(Self {
            account: self.account.clone(),
            share: Some(share),
            state: Arc::clone(&self.state),
            next: Arc::clone(&self.next),
        })
    }

    fn create_vault(&self, root: Uuid, header: Vec<u8>) -> Answer<'_, Uuid> {
        Box::pin(async move {
            let mut state = self.state();
            let lost = state.lose_answer.take();
            let id = state.next_vault.take().unwrap_or_else(|| self.id());
            if lost != Some(false) {
                let vault = ListedVault {
                    id,
                    root,
                    name: state.items[&root].1.name.clone(),
                    shared_by: None,
                    read_only: false,
                    in_trash: false,
                };
                let offered = OfferedHeader {
                    vault: id,
                    bytes: header,
                };
                state.vaults.push((vault, offered));
            }
            match lost {
                Some(_) => Err(PhoneVaultError::ServerUnreachable),
                None => Ok(id),
            }
        })
    }

    fn header<'a>(&'a self, vault: &'a ListedVault) -> Answer<'a, OfferedHeader> {
        Box::pin(async move {
            let state = self.state();
            let mut vaults = state.vaults.iter();
            let found = vaults.find(|(listed, _)| listed.id == vault.id);
            Ok(found.ok_or(PhoneVaultError::NotFound)?.1.clone())
        })
    }

    fn report_unlock_failure<'a>(&'a self, vault: &'a ListedVault) -> Answer<'a, ()> {
        Box::pin(async move {
            self.state().reports.push(vault.id);
            Ok(())
        })
    }

    fn max_file_bytes(&self) -> Answer<'_, u64> {
        Box::pin(async move { Ok(self.state().limit) })
    }

    fn list(&self, folder: Uuid) -> Answer<'_, Vec<VaultItem>> {
        Box::pin(async move {
            let state = self.files();
            let here = state.items.values().filter(|(parent, _)| *parent == folder);
            Ok(here.map(|(_, item)| item.clone()).collect())
        })
    }

    fn create_folder(&self, parent: Uuid, name: String) -> Answer<'_, Uuid> {
        Box::pin(async move {
            let node_id = self.id();
            let item = VaultItem {
                node_id,
                kind: NodeKind::Folder,
                name,
                current_revision: None,
                size: None,
                updated_at: None,
            };
            self.files().items.insert(node_id, (parent, item));
            Ok(node_id)
        })
    }

    fn rename(&self, node: Uuid, _parent: Uuid, name: String) -> Answer<'_, ()> {
        Box::pin(async move {
            let mut state = self.files();
            let (_, item) = state
                .items
                .get_mut(&node)
                .ok_or(PhoneVaultError::NotFound)?;
            item.name = name;
            Ok(())
        })
    }

    fn delete(&self, node: Uuid, _revision: Option<Uuid>) -> Answer<'_, ()> {
        Box::pin(async move {
            let gone = self.files().items.remove(&node);
            gone.map(drop).ok_or(PhoneVaultError::NotFound)
        })
    }

    fn revision(&self, revision: Uuid) -> Answer<'_, RevisionView> {
        Box::pin(async move {
            let state = self.files();
            let stored = state
                .revisions
                .get(&revision)
                .ok_or(PhoneVaultError::NotFound)?;
            let blocks: Vec<_> = stored
                .content
                .chunks(BLOCK_SIZE)
                .map(sc_ids::hash_block)
                .collect();
            Ok(RevisionView {
                revision_id: revision,
                content_hash: sync_core_proto::rollup(&blocks),
                blocklist: blocks,
                size: stored.content.len() as u64,
                client_mtime: None,
                client_meta: Some(stored.client_meta.clone()),
            })
        })
    }

    fn upload(&self, file: SealedFile, progress: Arc<dyn ProgressSink>) -> Answer<'_, ()> {
        Box::pin(async move {
            let len = file.content.len().unwrap();
            let content = file.content.read_at(0, u32::try_from(len).unwrap());
            let (node_id, revision) = (self.id(), self.id());
            let item = VaultItem {
                node_id,
                kind: NodeKind::File,
                name: file.name,
                current_revision: Some(revision),
                size: Some(len),
                updated_at: None,
            };
            let mut state = self.files();
            state.items.insert(node_id, (file.parent, item));
            let stored = Revision {
                content: content.unwrap().to_vec(),
                client_meta: file.client_meta,
            };
            state.revisions.insert(revision, stored);
            progress.on_progress(len, len);
            Ok(())
        })
    }

    fn download(&self, revision: RevisionRef, sink: Arc<dyn DownloadSink>) -> Answer<'_, ()> {
        Box::pin(async move {
            let content = self.files().revisions[&revision.revision_id]
                .content
                .clone();
            for (index, block) in content.chunks(BLOCK_SIZE).enumerate() {
                let offset = index as u64 * BLOCK_SIZE as u64;
                sink.write_verified(offset, Bytes::copy_from_slice(block))
                    .unwrap();
            }
            sink.finish(true).unwrap();
            Ok(())
        })
    }
}

/// A file of the host.
pub(super) struct HostFile(pub(super) Vec<u8>);

impl FileSource for HostFile {
    fn len(&self) -> io::Result<u64> {
        Ok(self.0.len() as u64)
    }

    /// As a host may, at most 300,000 bytes at once.
    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        let from = usize::try_from(offset).unwrap();
        let until = (from + (len as usize).min(300_000)).min(self.0.len());
        Ok(Bytes::copy_from_slice(&self.0[from..until]))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        Ok(FileIdentity {
            size: self.0.len() as u64,
            mtime_ns: 0,
        })
    }
}

/// Where the host saves a file: the bytes and how it ended.
#[derive(Default)]
pub(super) struct HostTarget {
    pub(super) bytes: Mutex<Vec<u8>>,
    pub(super) ended: Mutex<Vec<bool>>,
}

impl DownloadSink for HostTarget {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> io::Result<()> {
        let mut written = self.bytes.lock().unwrap();
        assert_eq!(written.len() as u64, offset);
        written.extend_from_slice(&bytes);
        Ok(())
    }

    fn finish(&self, verified: bool) -> io::Result<()> {
        self.ended.lock().unwrap().push(verified);
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Progress(pub(super) Mutex<Vec<(u64, u64)>>);

impl ProgressSink for Progress {
    fn on_progress(&self, done: u64, total: u64) {
        self.0.lock().unwrap().push((done, total));
    }
}
