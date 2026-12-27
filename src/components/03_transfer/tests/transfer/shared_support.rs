//! The world of the `SharedUploads` tests (AZ-4670): the owner's folder `shared` with the file `f.txt`, shared with
//! the editors Mia and Noah, and `PgSharedUploads` over the rig's uploads, the real tree of 02 and the guard of 06.

use std::sync::Arc;

use contracts::{
    BatchCommit, BatchResult, BlockAck, CommitServiceError, CommitUpload, Committed, ShareGuard,
    ShareRole, SharedScope, SharedUploads, Staged, StartUpload, StartUploadOutcome, UploadError,
};
use sc_ids::hash_block;
use sunnycloud_sharing::PgShareGuard;
use sunnycloud_transfer::{PgSharedUploads, TransferConfig};
use sunnycloud_tree::PgSharedTree;
use uuid::Uuid;

use crate::transfer::batch_support::StagedFile;
use crate::transfer::commit_support::commit_request;
use crate::transfer::put_support::{Upload, body};
use crate::transfer::start_support::{Rig, request, started, transfer_config};

pub struct Shared {
    pub rig: Rig,
    pub uploads: Arc<PgSharedUploads>,
    pub folder: Uuid,
    pub private: Uuid,
    /// `f.txt` in the shared folder.
    pub file: Committed,
    pub mia: SharedScope,
    pub noah: SharedScope,
}

impl Shared {
    pub async fn new() -> Shared {
        Shared::with_config(transfer_config()).await
    }

    pub async fn with_config(config: TransferConfig) -> Shared {
        let rig = Rig::with_config(config).await;
        let folder = make(&rig, "shared").await;
        let private = make(&rig, "private").await;
        let first = rig
            .upload_bytes("f.txt", "owner-f", b"first".to_vec())
            .await;
        rig.send_all(&first).await;
        let file = rig
            .commit(commit_request(&first, folder, "f.txt", None))
            .await
            .expect("the owner's file");
        let mia = share(&rig, folder, ShareRole::Editor).await;
        let noah = share(&rig, folder, ShareRole::Editor).await;
        let uploads = Arc::new(uploads_of(&rig, Arc::new(PgShareGuard)));
        Shared {
            rig,
            uploads,
            folder,
            private,
            file,
            mia,
            noah,
        }
    }

    /// Drops every progress entry, as a process restart does.
    pub fn restart(&mut self) {
        self.rig.restart();
        self.uploads = Arc::new(uploads_of(&self.rig, Arc::new(PgShareGuard)));
    }

    pub async fn start(
        &self,
        scope: &SharedScope,
        request: StartUpload,
    ) -> Result<StartUploadOutcome, UploadError> {
        self.uploads.start_upload(scope, request).await
    }

    /// A started upload of `data` named `name` into the shared folder, on `base` when given.
    pub async fn upload(
        &self,
        scope: &SharedScope,
        name: &str,
        key: &str,
        data: Vec<u8>,
        base: Option<Uuid>,
    ) -> Upload {
        let declared = i64::try_from(data.len()).expect("size");
        let start = StartUpload {
            base_revision: base,
            ..request(self.folder, name, declared, key)
        };
        let id = started(self.start(scope, start).await).upload_id;
        let blob = self.rig.blob_of(id).await;
        Upload { id, blob, data }
    }

    pub async fn put(
        &self,
        scope: &SharedScope,
        upload: &Upload,
        index: u32,
    ) -> Result<BlockAck, UploadError> {
        let bytes = upload.block(index);
        let (stream, _) = body(bytes, 256 * 1024);
        let (hash, length) = (upload.hash(index), bytes.len() as u64);
        self.uploads
            .put_block(scope, upload.id, index, hash, stream, length)
            .await
    }

    pub async fn send_all(&self, scope: &SharedScope, upload: &Upload) {
        for index in 0..upload.block_count() {
            self.put(scope, upload, index).await.expect("block");
        }
    }

    pub async fn commit(
        &self,
        scope: &SharedScope,
        request: CommitUpload,
    ) -> Result<Committed, CommitServiceError> {
        self.uploads.commit_upload(scope, "Mia", request).await
    }

    pub async fn stage(
        &self,
        scope: &SharedScope,
        file: &StagedFile,
    ) -> Result<Staged, UploadError> {
        let (stream, _) = body(&file.data, 64 * 1024);
        let (hash, length) = (hash_block(&file.data), file.data.len() as u64);
        self.uploads
            .stage_small(scope, file.key, Some(hash), stream, length)
            .await
    }

    pub async fn commit_batch(
        &self,
        scope: &SharedScope,
        request: BatchCommit,
    ) -> Result<BatchResult, CommitServiceError> {
        self.uploads.commit_batch(scope, "Mia", request).await
    }

    pub async fn end(&self, scope: &SharedScope) {
        self.rig
            .exec(&format!(
                "DELETE FROM node_shares WHERE id = '{}'",
                scope.share_id()
            ))
            .await;
    }

    /// The content hash, the folder and the author of the current revision of `node`.
    pub async fn current(&self, node: Uuid) -> (Vec<u8>, Option<Uuid>, Option<Uuid>) {
        let mut conn = self.rig.owner().await;
        let row = sqlx::query_as(
            "SELECT r.content_hash, n.parent_id, r.created_by FROM nodes n \
             JOIN revisions r ON r.id = n.current_revision_id WHERE n.id = $1",
        )
        .bind(node)
        .fetch_one(&mut conn)
        .await
        .expect("current revision");
        crate::transfer::start_support::close(conn).await;
        row
    }

    pub async fn finish(self) {
        let Shared { rig, uploads, .. } = self;
        drop(uploads);
        rig.finish().await;
    }
}

/// The uploads of members over the rig's service, where a commit asks `guard` about the share.
pub fn uploads_of(rig: &Rig, guard: Arc<dyn ShareGuard>) -> PgSharedUploads {
    let tree = PgSharedTree::new(rig.tree_reader(), rig.commit.tree_service(), guard);
    PgSharedUploads::new(
        Arc::clone(&rig.service),
        Arc::new(tree),
        Arc::new(PgShareGuard),
    )
}

async fn make(rig: &Rig, name: &str) -> Uuid {
    rig.commit
        .tree()
        .create_folder(rig.account, rig.root, name)
        .await
        .expect("create folder")
        .id
}

/// A share of `node` with a new person, as 06 opens it.
pub async fn share(rig: &Rig, node: Uuid, role: ShareRole) -> SharedScope {
    let (member, _) = rig.other_account().await;
    let id = Uuid::new_v4();
    let code = match role {
        ShareRole::Viewer => "viewer",
        ShareRole::Editor => "editor",
    };
    rig.exec(&format!(
        "INSERT INTO node_shares (id, account_id, node_id, member_id, role, created_at) \
         VALUES ('{id}', '{}', '{node}', '{member}', '{code}', 'epoch'::timestamptz)",
        rig.account
    ))
    .await;
    SharedScope::from_share(id, rig.account, member, node, role)
}
