//! `SharedTree` (ADR-020, contract `user_shares.md`): the tree as a member of a share sees and changes it. Reads
//! check the reach in the transaction that reads; changes run the mutations of `crate::service` with
//! [`Access::Shared`], whose checks are here too.

use std::sync::Arc;

use contracts::{
    AccountGuardError, CommitEffect, Fault, FolderChanges, FolderWatch, FolderWatchError,
    ListingPage, LiveFile, LiveFileLookup, NodeKind, NodeView, PublishEntry, PublishResult,
    RevisionView, ShareGuard, ShareGuardError, ShareRole, SharedScope, SharedTree, TreeCommitError,
    TreeReaderError, TreeServiceError, async_trait,
};
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use uuid::Uuid;

use crate::folder_watch::{CHANGE_BATCH, WATCH_LIMIT};
use crate::publish::Commit;
use crate::reader::{Listing, PgTreeReader, live_file_in};
use crate::service::{PgTreeService, unexpected};
use crate::{maintenance_repo, node_repo, reader, revision_repo, shared_repo};

/// Who changes the tree: the account itself, a member through a share, or a visitor through an upload link.
#[derive(Clone, Copy)]
pub(crate) enum Access<'a> {
    Own,
    Shared {
        scope: &'a SharedScope,
        guard: &'a dyn ShareGuard,
    },
    /// A visitor of this upload link, who only adds files (ADR-027).
    Link(Uuid),
}

/// Why a change does not start.
pub(crate) enum Refused {
    AccountNotActive,
    NotFound,
    Forbidden,
    Unexpected(Fault),
}

impl Refused {
    pub(crate) fn change(self) -> TreeServiceError {
        match self {
            Refused::AccountNotActive => TreeServiceError::AccountNotActive,
            Refused::NotFound => TreeServiceError::NotFound,
            Refused::Forbidden => TreeServiceError::Forbidden,
            Refused::Unexpected(fault) => TreeServiceError::Unexpected(fault),
        }
    }

    pub(crate) fn commit(self) -> TreeCommitError {
        match self {
            Refused::AccountNotActive => TreeCommitError::AccountNotActive,
            Refused::NotFound => TreeCommitError::NotFound,
            Refused::Forbidden => TreeCommitError::Forbidden,
            Refused::Unexpected(fault) => TreeCommitError::Unexpected(fault),
        }
    }
}

impl PgTreeService {
    /// The first step of every change. For a member it also holds the share and takes the owner's lock, so that no
    /// end of the share and no move runs between the checks and the commit.
    pub(crate) async fn admit(
        &self,
        tx: &mut DbTx,
        account: Uuid,
        access: Access<'_>,
    ) -> Result<(), Refused> {
        let active = self.guard.ensure_active(tx, account).await;
        let Access::Shared { scope, guard } = access else {
            return active.map_err(|error| match error {
                AccountGuardError::AccountNotActive => Refused::AccountNotActive,
                AccountGuardError::Unexpected(fault) => Refused::Unexpected(fault),
            });
        };
        active.map_err(|error| match error {
            AccountGuardError::AccountNotActive => Refused::NotFound,
            AccountGuardError::Unexpected(fault) => Refused::Unexpected(fault),
        })?;
        guard
            .hold_for_write(tx, scope)
            .await
            .map_err(|error| match error {
                ShareGuardError::Ended => Refused::NotFound,
                ShareGuardError::ReadOnly => Refused::Forbidden,
                ShareGuardError::Unexpected(fault) => Refused::Unexpected(fault),
            })?;
        tx.advisory_lock_account(account)
            .await
            .map_err(|error| Refused::Unexpected(Box::new(error)))
    }
}

impl Access<'_> {
    /// The member who writes; `None` for the account itself.
    pub(crate) fn member(self) -> Option<Uuid> {
        match self {
            Access::Own | Access::Link(_) => None,
            Access::Shared { scope, .. } => Some(scope.member()),
        }
    }

    pub(crate) fn upload_link(self) -> Option<Uuid> {
        match self {
            Access::Link(link) => Some(link),
            Access::Own | Access::Shared { .. } => None,
        }
    }

    /// Whether a save may go to this file, which may be deleted below the shared item. The caller reads the deleted
    /// folders it will bring back before it asks: the owner's delete takes no account lock, and a shared folder
    /// deleted in between is then refused here instead of brought back.
    pub(crate) async fn may_save(self, tx: &mut DbTx, file: Uuid) -> Result<bool, DbError> {
        match self {
            Access::Own => Ok(true),
            Access::Link(_) => Ok(false),
            Access::Shared { scope, .. } => {
                shared_repo::saveable(tx, scope.owner(), scope.top(), file).await
            }
        }
    }

    /// Whether `node` is the shared item itself: a copy made beside it is outside the share.
    pub(crate) fn is_top(self, node: Uuid) -> bool {
        matches!(self, Access::Shared { scope, .. } if scope.top() == node)
    }

    /// The folder a node is added to.
    pub(crate) async fn check_parent(
        self,
        tx: &mut DbTx,
        parent: Uuid,
    ) -> Result<(), TreeServiceError> {
        match self {
            Access::Own | Access::Link(_) => Ok(()),
            Access::Shared { scope, .. } => require_reach(tx, scope, parent).await,
        }
    }

    /// The node that is renamed, moved or deleted. `takes_away` is a move or a delete, which would take a vault
    /// below the node along.
    pub(crate) async fn check_changed(
        self,
        tx: &mut DbTx,
        node: Uuid,
        takes_away: bool,
    ) -> Result<(), TreeServiceError> {
        let Access::Shared { scope, .. } = self else {
            return Ok(());
        };
        require_reach(tx, scope, node).await?;
        if node == scope.top() {
            return Err(TreeServiceError::Forbidden);
        }
        if takes_away
            && shared_repo::vault_below(tx, scope.owner(), node)
                .await
                .map_err(unexpected)?
        {
            return Err(TreeServiceError::VaultBoundary);
        }
        Ok(())
    }
}

async fn require_reach(
    tx: &mut DbTx,
    scope: &SharedScope,
    node: Uuid,
) -> Result<(), TreeServiceError> {
    if shared_repo::in_reach(tx, scope.owner(), scope.top(), node)
        .await
        .map_err(unexpected)?
    {
        Ok(())
    } else {
        Err(TreeServiceError::NotFound)
    }
}

async fn require_readable(
    tx: &mut DbTx,
    scope: &SharedScope,
    node: Uuid,
) -> Result<(), TreeReaderError> {
    if shared_repo::in_reach(tx, scope.owner(), scope.top(), node)
        .await
        .map_err(reader::unexpected)?
    {
        Ok(())
    } else {
        Err(TreeReaderError::NotFound)
    }
}

pub struct PgSharedTree {
    pub(crate) reader: Arc<PgTreeReader>,
    service: Arc<PgTreeService>,
    guard: Arc<dyn ShareGuard>,
    pub(crate) watch_limit: usize,
    pub(crate) change_batch: usize,
}

impl PgSharedTree {
    pub fn new(
        reader: Arc<PgTreeReader>,
        service: Arc<PgTreeService>,
        guard: Arc<dyn ShareGuard>,
    ) -> Self {
        PgSharedTree {
            reader,
            service,
            guard,
            watch_limit: WATCH_LIMIT,
            change_batch: CHANGE_BATCH,
        }
    }

    /// The role as it was when the scope was opened, before any node is read; `admit` reads it again.
    fn access<'a>(&'a self, scope: &'a SharedScope) -> Result<Access<'a>, Refused> {
        match scope.role() {
            ShareRole::Viewer => Err(Refused::Forbidden),
            ShareRole::Editor => Ok(Access::Shared {
                scope,
                guard: self.guard.as_ref(),
            }),
        }
    }
}

#[async_trait]
impl SharedTree for PgSharedTree {
    async fn live_tops(&self, tops: &[(Uuid, Uuid)]) -> Result<Vec<NodeView>, TreeReaderError> {
        if tops.is_empty() {
            return Ok(Vec::new());
        }
        let (owners, nodes): (Vec<Uuid>, Vec<Uuid>) = tops.iter().copied().unzip();
        let (owners, nodes) = (&owners, &nodes);
        let mut items = maintenance_repo::in_system(
            &self.reader.db,
            "tree_live_tops",
            async |tx: &mut DbTx| {
                shared_repo::live_tops(tx, owners, nodes)
                    .await
                    .map_err(reader::unexpected)
            },
        )
        .await?;
        for item in &mut items {
            item.parent_id = None;
        }
        Ok(items)
    }

    async fn get_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<NodeView, TreeReaderError> {
        self.reader
            .read(scope.owner(), async |tx| {
                require_readable(tx, scope, node_id).await?;
                let mut view = node_repo::view(tx, scope.owner(), node_id)
                    .await
                    .map_err(reader::unexpected)?
                    .ok_or(TreeReaderError::NotFound)?;
                if node_id == scope.top() {
                    view.parent_id = None;
                }
                Ok(view)
            })
            .await
    }

    async fn list_children(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError> {
        let page = Listing {
            folder_id,
            after_name_key,
            limit,
            folders: false,
        };
        self.reader.list(scope.owner(), Some(scope), &page).await
    }

    async fn list_folders(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
        after_name_key: Option<&str>,
        limit: u32,
    ) -> Result<ListingPage, TreeReaderError> {
        let page = Listing {
            folder_id,
            after_name_key,
            limit,
            folders: true,
        };
        self.reader.list(scope.owner(), Some(scope), &page).await
    }

    async fn watch_folder(
        &self,
        scope: &SharedScope,
        folder_id: Uuid,
    ) -> Result<FolderWatch, FolderWatchError> {
        self.start_watch(scope, folder_id).await
    }

    async fn folder_changes(
        &self,
        scope: &SharedScope,
        watch: &mut FolderWatch,
    ) -> Result<FolderChanges, FolderWatchError> {
        self.changes_since(scope, watch).await
    }

    async fn resolve_live_file(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
    ) -> Result<LiveFileLookup, TreeReaderError> {
        let found = self
            .reader
            .read(scope.owner(), async |tx| {
                require_readable(tx, scope, node_id).await?;
                live_file_in(tx, scope.owner(), node_id).await
            })
            .await;
        match found {
            Ok(LiveFileLookup::Found(file)) => Ok(LiveFileLookup::Found(LiveFile {
                revision: file
                    .revision
                    .map(|revision| for_member(revision, file.vault)),
                ..file
            })),
            Err(TreeReaderError::NotFound) => Ok(LiveFileLookup::Gone),
            other => other,
        }
    }

    async fn get_revision(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<RevisionView, TreeReaderError> {
        self.reader
            .read(scope.owner(), async |tx| {
                let revision = revision_repo::revision(tx, scope.owner(), revision_id)
                    .await
                    .map_err(reader::unexpected)?
                    .ok_or(TreeReaderError::NotFound)?;
                require_readable(tx, scope, revision.node_id).await?;
                let node = node_repo::view(tx, scope.owner(), revision.node_id)
                    .await
                    .map_err(reader::unexpected)?;
                let Some(node) = node.filter(|node| node.current_revision_id == Some(revision_id))
                else {
                    return Err(TreeReaderError::NotFound);
                };
                Ok(for_member(revision, node.vault))
            })
            .await
    }

    async fn file_to_save(
        &self,
        scope: &SharedScope,
        revision_id: Uuid,
    ) -> Result<Option<Uuid>, TreeReaderError> {
        self.reader
            .read(scope.owner(), async |tx| {
                let (owner, top) = (scope.owner(), scope.top());
                let shared = node_repo::view(tx, owner, top)
                    .await
                    .map_err(reader::unexpected)?;
                if shared.is_some_and(|node| node.kind == NodeKind::File) {
                    let live = shared_repo::in_reach(tx, owner, top, top)
                        .await
                        .map_err(reader::unexpected)?;
                    return Ok(live.then_some(top));
                }
                let Some(revision) = revision_repo::revision(tx, scope.owner(), revision_id)
                    .await
                    .map_err(reader::unexpected)?
                else {
                    return Ok(None);
                };
                let saveable =
                    shared_repo::saveable(tx, scope.owner(), scope.top(), revision.node_id)
                        .await
                        .map_err(reader::unexpected)?;
                Ok(saveable.then_some(revision.node_id))
            })
            .await
    }

    async fn create_folder(
        &self,
        scope: &SharedScope,
        parent_id: Uuid,
        name: &str,
    ) -> Result<NodeView, TreeServiceError> {
        let access = self.access(scope).map_err(Refused::change)?;
        self.service
            .create_folder_as(scope.owner(), access, parent_id, name)
            .await
    }

    async fn update_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        new_name: Option<&str>,
        new_parent: Option<Uuid>,
    ) -> Result<NodeView, TreeServiceError> {
        let access = self.access(scope).map_err(Refused::change)?;
        self.service
            .update_node_as(scope.owner(), access, node_id, new_name, new_parent)
            .await
    }

    async fn delete_node(
        &self,
        scope: &SharedScope,
        node_id: Uuid,
        base_revision: Option<Uuid>,
    ) -> Result<(), TreeServiceError> {
        let access = self.access(scope).map_err(Refused::change)?;
        self.service
            .delete_node_as(scope.owner(), access, node_id, base_revision)
            .await
    }

    async fn publish(
        &self,
        scope: &SharedScope,
        label: &str,
        entries: Vec<PublishEntry>,
        effects: Vec<Arc<dyn CommitEffect>>,
        now: Timestamp,
    ) -> Result<PublishResult, TreeCommitError> {
        let access = self.access(scope).map_err(Refused::commit)?;
        let commit = Commit {
            account: scope.owner(),
            label,
            access,
            now,
        };
        self.service.publish_as(&commit, &entries, &effects).await
    }
}

/// The owner's device stays private, but a file in a vault keeps its `client_meta`: it carries the wrapped file key
/// and header the member of the shared vault needs to open it (ADR-007, ADR-021). A member reaches a vault file only
/// through a share of that vault's root.
fn for_member(revision: RevisionView, vault: bool) -> RevisionView {
    if vault {
        return revision;
    }
    RevisionView {
        client_meta: None,
        ..revision
    }
}
