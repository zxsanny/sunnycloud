//! The world of the `LinkUploads` tests (AZ-4788): the owner's folder `inbox` with the file `f.txt`, an upload link on
//! it made and revoked by the real 06, and `PgLinkUploads` over the rig's uploads, the real tree and 06's guard.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    BlockAck, CommitLinkBatch, CommitLinkUpload, CommitServiceError, CreatedShare, EntryError,
    LinkBatchEntry, LinkUploadOutcome, LinkUploads, PublicShareError, PublicShareService,
    ShareService, Staged, StartLinkUpload, UploadError, UploadLinkScope,
};
use sc_audit::AuditWriter;
use sc_config::Secret;
use sc_ids::hash_block;
use sc_ratelimit::{AbuseLimiter, LimitSpec, LimitTable};
use sunnycloud_sharing::{PgShareService, PgUploadLinkGuard, ShareConfig};
use sunnycloud_transfer::{PgLinkUploads, PgUploadLinkSessions, TransferConfig};
use uuid::Uuid;

use crate::transfer::batch_support::StagedFile;
use crate::transfer::commit_support::{blocklist, commit_request};
use crate::transfer::put_support::{Upload, body};
use crate::transfer::start_support::{GIB, Rig, transfer_config};

pub const VISITOR: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9));
pub const DAY: Duration = Duration::from_secs(24 * 3600);

pub struct Inbox {
    pub rig: Rig,
    pub uploads: Arc<PgLinkUploads>,
    pub shares: PgShareService,
    pub folder: Uuid,
    /// The owner's `f.txt` in the folder.
    pub file: Uuid,
    pub link: CreatedShare,
}

impl Inbox {
    pub async fn new(limit: i64) -> Inbox {
        Inbox::with_config(transfer_config(), limit).await
    }

    pub async fn with_config(config: TransferConfig, limit: i64) -> Inbox {
        let rig = Rig::with_config(config).await;
        let folder = rig
            .commit
            .tree()
            .create_folder(rig.account, rig.root, "inbox")
            .await
            .expect("create folder")
            .id;
        let own = rig
            .upload_bytes("f.txt", "owner-f", b"the owner's".to_vec())
            .await;
        rig.send_all(&own).await;
        let file = rig
            .commit(commit_request(&own, folder, "f.txt", None))
            .await
            .expect("the owner's file")
            .node_id;
        let audit = AuditWriter::new(rig.fixture.api.clone(), rig.clock.clone());
        let minute = LimitSpec::new(1000, Duration::from_secs(60));
        let limiter = AbuseLimiter::new(rig.clock.clone(), LimitTable::new(minute, minute))
            .expect("limit table");
        let shares = PgShareService::new(
            rig.fixture.api.clone(),
            rig.clock.clone(),
            rig.tree_reader(),
            audit.clone(),
            Arc::new(limiter),
            Arc::new(PgUploadLinkSessions),
            &share_config(),
        )
        .expect("share service");
        let guard = Arc::new(PgUploadLinkGuard::new(rig.clock.clone(), audit));
        let uploads = Arc::new(PgLinkUploads::new(Arc::clone(&rig.service), guard));
        let link = shares
            .create(rig.account, folder, Some(DAY), None, Some(limit))
            .await
            .expect("upload link");
        Inbox {
            rig,
            uploads,
            shares,
            folder,
            file,
            link,
        }
    }

    pub async fn scope_of(&self, link: &CreatedShare) -> Result<UploadLinkScope, PublicShareError> {
        self.shares
            .authorize_upload(&link.token, None, VISITOR)
            .await
    }

    pub async fn scope(&self) -> UploadLinkScope {
        self.scope_of(&self.link).await.expect("a live link")
    }

    pub async fn revoke(&self) {
        self.shares
            .revoke(self.rig.account, self.link.id)
            .await
            .expect("revoke");
    }

    pub async fn start(
        &self,
        scope: &UploadLinkScope,
        name: &str,
        size: i64,
        key: Uuid,
    ) -> Result<LinkUploadOutcome, UploadError> {
        self.uploads
            .start_upload(scope, start(name, size, key))
            .await
    }

    pub async fn upload(&self, scope: &UploadLinkScope, name: &str, data: Vec<u8>) -> Upload {
        let size = i64::try_from(data.len()).expect("size");
        let id = match self.start(scope, name, size, Uuid::new_v4()).await {
            Ok(LinkUploadOutcome::Started(started)) => started.upload_id,
            other => panic!("expected a session, got {other:?}"),
        };
        let blob = self.rig.blob_of(id).await;
        Upload { id, blob, data }
    }

    pub async fn put(
        &self,
        scope: &UploadLinkScope,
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

    pub async fn send_all(&self, scope: &UploadLinkScope, upload: &Upload) {
        for index in 0..upload.block_count() {
            self.put(scope, upload, index).await.expect("block");
        }
    }

    pub async fn commit(
        &self,
        scope: &UploadLinkScope,
        upload: &Upload,
        name: &str,
    ) -> Result<(), CommitServiceError> {
        self.uploads
            .commit_upload(scope, commit(upload, name))
            .await
    }

    pub async fn stage(
        &self,
        scope: &UploadLinkScope,
        file: &StagedFile,
    ) -> Result<Staged, UploadError> {
        let (stream, _) = body(&file.data, 64 * 1024);
        let hash = (!file.data.is_empty()).then(|| hash_block(&file.data));
        self.uploads
            .stage_small(scope, file.key, hash, stream, file.data.len() as u64)
            .await
    }

    pub async fn commit_batch(
        &self,
        scope: &UploadLinkScope,
        commit_id: Uuid,
        files: &[&StagedFile],
    ) -> Result<Vec<Result<(), EntryError>>, CommitServiceError> {
        let entries = files
            .iter()
            .map(|file| LinkBatchEntry {
                staged_key: file.key,
                name: file.name.clone(),
                client_mtime: None,
            })
            .collect();
        self.uploads
            .commit_batch(scope, CommitLinkBatch { commit_id, entries })
            .await
    }

    /// What the owner sees on the link: received bytes and files.
    pub async fn received(&self) -> (i64, i32) {
        let listed = self
            .shares
            .list(self.rig.account, Some(self.folder))
            .await
            .expect("list");
        let upload = listed
            .iter()
            .find(|share| share.id == self.link.id)
            .and_then(|share| share.upload)
            .expect("the upload link");
        (upload.received_bytes, upload.received_files)
    }

    /// The live names in the folder, sorted.
    pub async fn names(&self) -> Vec<String> {
        let mut conn = self.rig.owner().await;
        let names = sqlx::query_scalar(
            "SELECT name FROM nodes WHERE parent_id = $1 AND deleted_at IS NULL ORDER BY name",
        )
        .bind(self.folder)
        .fetch_all(&mut conn)
        .await
        .expect("names");
        crate::transfer::start_support::close(conn).await;
        names
    }

    pub async fn files_of_link(&self) -> i64 {
        self.rig
            .count(&format!(
                "SELECT count(*) FROM revisions WHERE upload_link_id = '{}' AND created_by IS NULL",
                self.link.id
            ))
            .await
    }

    pub async fn finish(self) {
        let Inbox {
            rig,
            uploads,
            shares,
            ..
        } = self;
        drop((uploads, shares));
        rig.finish().await;
    }
}

pub fn start(name: &str, size: i64, key: Uuid) -> StartLinkUpload {
    StartLinkUpload {
        name: name.to_owned(),
        declared_size: size,
        client_key: key.to_string(),
    }
}

pub fn commit(upload: &Upload, name: &str) -> CommitLinkUpload {
    CommitLinkUpload {
        upload_id: upload.id,
        name: name.to_owned(),
        blocklist: blocklist(upload),
        client_mtime: None,
    }
}

pub fn small(name: &str, data: &[u8]) -> StagedFile {
    StagedFile {
        key: Uuid::new_v4(),
        name: name.to_owned(),
        data: data.to_vec(),
    }
}

pub const ROOM: i64 = 10 * GIB;

fn share_config() -> ShareConfig {
    ShareConfig {
        default_ttl: DAY,
        max_ttl: 30 * DAY,
        lookup_cache: Duration::from_secs(5),
        grant_ttl: Duration::from_secs(600),
        wrong_password_limit: 5,
        wrong_password_window: Duration::from_secs(60),
        invalid_token_limit: 1000,
        password_max_concurrency: 1,
        argon2_params: None,
        grant_key: Secret::new("0123456789abcdef0123456789abcdef0123456789abcdef".to_owned()),
    }
}
