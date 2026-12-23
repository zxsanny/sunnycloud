//! [`RoomFile`] over the rest of the server: the tree and its shares for the rights, 03 for the content, PostgreSQL for
//! the journal.

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use contracts::{
    BlobError, CommitService, Committed, DownloadOptions, DownloadService, LiveCaller, LiveEnd,
    LiveFileLookup, NodeKind, NodeSelector, PeopleDirectory, RevisionOrCurrent, SaveTrouble,
    SealedSecret, SecretSealer, ShareRole, SharedScope, SharedTree, SharedUploads, TreeReader,
    TreeReaderError, UploadService, UserShareError, UserShareService,
};
use futures_util::StreamExt;
use sc_clock::Clock;
use sc_db::{Db, DbError, RunError, Scope};
use sc_observability::log_error;
use uuid::Uuid;

use crate::content::{self, Content, Kind};
use crate::journal_repo::{self, Editor, RoomRow};
use crate::ports::{Access, Found, JournalFailed, Kept, RoomFile, Stored, Whole};
use crate::room::LiveLimits;
use crate::send::{Sender, Target};

/// The device in the history and in conflict copies when the owner saves for somebody who may not any more.
const OWN_LABEL: &str = "live editing";

/// The ports 22 calls, each the instance every other consumer has.
pub struct LivePorts {
    pub db: Db,
    pub clock: Arc<dyn Clock>,
    pub sealer: Arc<dyn SecretSealer>,
    pub tree: Arc<dyn TreeReader>,
    pub shared_tree: Arc<dyn SharedTree>,
    pub shares: Arc<dyn UserShareService>,
    pub people: Arc<dyn PeopleDirectory>,
    pub downloads: Arc<dyn DownloadService>,
    pub uploads: Arc<dyn UploadService>,
    pub commits: Arc<dyn CommitService>,
    pub shared_uploads: Arc<dyn SharedUploads>,
    /// The socket of the Office process; without one no office file is opened.
    pub office: Option<PathBuf>,
}

impl LivePorts {
    /// What `caller` may do with the file now.
    pub(crate) async fn access(&self, caller: &LiveCaller, node: Uuid) -> Result<Access, LiveEnd> {
        let (owner, may_edit, found) = match caller.share {
            None => {
                let found = self.tree.resolve_live_file(caller.account, node).await;
                (caller.account, true, found)
            }
            Some(share) => {
                let scope = self.scope(caller.account, share).await?;
                let found = self.shared_tree.resolve_live_file(&scope, node).await;
                (scope.owner(), scope.role() == ShareRole::Editor, found)
            }
        };
        let file = match found {
            Ok(LiveFileLookup::Found(file)) => file,
            Ok(LiveFileLookup::Gone) | Err(TreeReaderError::NotFound) => {
                return Err(LiveEnd::NotFound);
            }
            Err(error) => return Err(failed("the file was not read", &error)),
        };
        match file.revision {
            Some(revision) if file.kind == NodeKind::File && !file.vault => Ok(Access {
                owner,
                may_edit,
                revision: revision.id,
            }),
            _ => Err(LiveEnd::NotFound),
        }
    }

    async fn scope(&self, member: Uuid, share: Uuid) -> Result<SharedScope, LiveEnd> {
        self.shares
            .open(member, share)
            .await
            .map_err(|error| match error {
                UserShareError::Unexpected(_) => failed("the share was not read", &error),
                _ => LiveEnd::NotFound,
            })
    }
}

fn failed(what: &'static str, error: &(dyn Error + 'static)) -> LiveEnd {
    log_error!("live editing failed", kind = what, err = error);
    LiveEnd::Failed
}

fn journal_failed(what: &'static str, error: &(dyn Error + 'static)) -> JournalFailed {
    log_error!("live editing journal failed", kind = what, err = error);
    JournalFailed
}

fn one(error: RunError<DbError>) -> DbError {
    match error {
        RunError::Closure(error) | RunError::Db(error) => error,
    }
}

pub(crate) struct StoredFile {
    pub ports: Arc<LivePorts>,
    pub owner: Uuid,
    pub node: Uuid,
    pub limits: LiveLimits,
}

impl StoredFile {
    /// Binds a journal entry to its file.
    fn seal(&self, plain: &[u8]) -> Result<SealedSecret, BlobError> {
        self.ports.sealer.seal(self.node.as_bytes(), plain)
    }

    fn unseal(&self, sealed: &SealedSecret) -> Result<Vec<u8>, BlobError> {
        let plain = self.ports.sealer.open(self.node.as_bytes(), sealed)?;
        Ok(plain.to_vec())
    }

    async fn read_revision(&self, revision: Uuid, limit: usize) -> Result<Vec<u8>, LiveEnd> {
        let target = RevisionOrCurrent::Revision(revision);
        let mut download = self
            .ports
            .downloads
            .open_revision_content(self.owner, target, DownloadOptions::default())
            .await
            .map_err(|error| failed("the content was not opened", &error))?;
        let size = usize::try_from(download.total_size).unwrap_or(usize::MAX);
        if size > limit {
            return Err(LiveEnd::Unreadable);
        }
        let mut content = Vec::with_capacity(size);
        while let Some(part) = download.body.next().await {
            let part = part.map_err(|error| failed("the content was not read", &error))?;
            content.extend_from_slice(&part);
        }
        Ok(content)
    }

    /// From the trash, or from a folder in it, a file can come back, and then the edits are saved; its content goes
    /// only when it is deleted for good.
    async fn why_gone(&self) -> SaveTrouble {
        let node = NodeSelector::Id(self.node);
        match self.ports.tree.get_node(self.owner, node).await {
            Ok(file) if file.current_revision_id.is_some() => SaveTrouble::Other,
            Ok(_) | Err(TreeReaderError::NotFound) => SaveTrouble::Gone,
            Err(error) => trouble("the file was not read", &error),
        }
    }

    async fn commit(
        &self,
        by: Option<&LiveCaller>,
        base: Uuid,
        content: Vec<u8>,
    ) -> Result<Committed, SaveTrouble> {
        let ports = &self.ports;
        let file = ports
            .tree
            .get_node(self.owner, NodeSelector::Id(self.node))
            .await
            .map_err(|error| trouble("the file was not read", &error))?;
        let scope = match by {
            Some(LiveCaller {
                account,
                share: Some(share),
                ..
            }) => Some(
                ports
                    .scope(*account, *share)
                    .await
                    .map_err(|_| SaveTrouble::Other)?,
            ),
            _ => None,
        };
        let sender = Sender {
            ports,
            owner: self.owner,
            scope: scope.as_ref(),
            label: by.map_or(OWN_LABEL, |by| by.label.as_str()),
        };
        let target = Target {
            parent: file.parent_id.unwrap_or(self.node),
            name: file.name,
            base,
        };
        sender.send(target, content).await
    }
}

pub(crate) fn trouble(what: &'static str, error: &(dyn Error + 'static)) -> SaveTrouble {
    log_error!("live editing save failed", kind = what, err = error);
    SaveTrouble::Other
}

#[async_trait]
impl RoomFile for StoredFile {
    async fn access(&self, caller: &LiveCaller) -> Result<Access, LiveEnd> {
        self.ports.access(caller, self.node).await
    }

    async fn read(&self) -> Result<Found, LiveEnd> {
        let owner = LiveCaller {
            account: self.owner,
            label: String::new(),
            share: None,
        };
        let access = self.access(&owner).await?;
        let file = NodeSelector::Id(self.node);
        let file = match self.ports.tree.get_node(self.owner, file).await {
            Ok(file) => file,
            Err(TreeReaderError::NotFound) => return Err(LiveEnd::NotFound),
            Err(error) => return Err(failed("the file was not read", &error)),
        };
        let kind = Kind::of_name(&file.name);
        let limit = kind.most_bytes(&self.limits);
        Ok(Found {
            revision: access.revision,
            kind,
            content: self.read_revision(access.revision, limit).await?,
        })
    }

    async fn open(&self, kind: Kind, content: Vec<u8>) -> Result<Box<dyn Content>, LiveEnd> {
        let office = self.ports.office.as_deref();
        let now = self.ports.clock.now_utc();
        content::open(kind, content, &self.limits, office, now).await
    }

    async fn restore(&self, form: u8, updates: &[Vec<u8>]) -> Result<Box<dyn Content>, LiveEnd> {
        content::restore(form, updates, &self.limits, self.ports.office.as_deref()).await
    }

    async fn save(
        &self,
        by: Option<&LiveCaller>,
        base: Uuid,
        content: Vec<u8>,
    ) -> Result<Stored, SaveTrouble> {
        // A commit on a deleted file would bring it back.
        let found = self.ports.tree.resolve_live_file(self.owner, self.node);
        match found.await {
            Ok(LiveFileLookup::Found(_)) => {}
            Ok(LiveFileLookup::Gone) | Err(TreeReaderError::NotFound) => {
                return Err(self.why_gone().await);
            }
            Err(error) => return Err(trouble("the file was not read", &error)),
        }
        let committed = self.commit(by, base, content).await?;
        Ok(Stored {
            revision: committed.revision_id,
            copy: committed.conflict_copy.is_some(),
        })
    }

    async fn kept(&self) -> Result<Option<Kept>, JournalFailed> {
        let found = self
            .ports
            .db
            .run(Scope::Account(self.owner), async |tx| {
                journal_repo::find(tx, self.owner, self.node).await
            })
            .await
            .map_err(|error| journal_failed("read", &one(error)))?;
        let Some((room, later)) = found else {
            return Ok(None);
        };
        let mut updates = Vec::with_capacity(later.len() + 1);
        for sealed in std::iter::once(&room.state).chain(&later) {
            let plain = self.unseal(sealed);
            updates.push(plain.map_err(|error| journal_failed("open", &error))?);
        }
        Ok(Some(Kept {
            room_id: room.room_id,
            base: room.base,
            form: u8::try_from(room.form).unwrap_or(0),
            unsaved_by: room.unsaved_by.map(|(account, label, share)| LiveCaller {
                account,
                label,
                share,
            }),
            updates,
        }))
    }

    async fn keep_whole(&self, whole: Whole<'_>) -> Result<(), JournalFailed> {
        let state = self.seal(whole.state);
        let room = RoomRow {
            room_id: whole.room_id,
            base: whole.base,
            form: i16::from(whole.form),
            state: state.map_err(|error| journal_failed("seal", &error))?,
            unsaved_by: whole.unsaved_by.map(editor),
        };
        self.ports
            .db
            .run(Scope::Account(self.owner), async |tx| {
                journal_repo::put(tx, self.owner, self.node, &room).await
            })
            .await
            .map_err(|error| journal_failed("replace", &one(error)))
    }

    async fn keep_edits(&self, by: &LiveCaller, updates: &[Vec<u8>]) -> Result<(), JournalFailed> {
        let sealed: Result<Vec<SealedSecret>, BlobError> =
            updates.iter().map(|update| self.seal(update)).collect();
        let sealed = sealed.map_err(|error| journal_failed("seal", &error))?;
        let by = editor(by);
        self.ports
            .db
            .run(Scope::Account(self.owner), async |tx| {
                journal_repo::append(tx, self.owner, self.node, &by, sealed).await
            })
            .await
            .map_err(|error| journal_failed("append", &one(error)))
    }

    async fn forget(&self) -> Result<(), JournalFailed> {
        self.ports
            .db
            .run(Scope::Account(self.owner), async |tx| {
                journal_repo::delete(tx, self.owner, self.node).await
            })
            .await
            .map_err(|error| journal_failed("delete", &one(error)))
    }
}

fn editor(caller: &LiveCaller) -> Editor {
    (caller.account, caller.label.clone(), caller.share)
}
