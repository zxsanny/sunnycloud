//! The way of a save into the tree: staged in one piece or in blocks, then committed on top of the revision it is from.

use std::error::Error;

use bytes::Bytes;
use contracts::{
    BatchCommit, BatchEntry, BatchEntryResult, ByteStream, CommitActor, CommitServiceError,
    CommitUpload, Committed, EntryError, SaveTrouble, SharedScope, StartUpload, StartUploadOutcome,
    UploadError,
};
use futures_util::stream;
use sc_ids::{BLOCK_SIZE, Hash32, hash_block, new_id};
use sc_observability::log_warn;
use uuid::Uuid;

use crate::store::{LivePorts, trouble};

/// Whose name a save goes under, and through what: the owner's own tree, or a share of it.
pub(crate) struct Sender<'a> {
    pub ports: &'a LivePorts,
    pub owner: Uuid,
    pub scope: Option<&'a SharedScope>,
    pub label: &'a str,
}

/// The file a save goes to.
pub(crate) struct Target {
    pub parent: Uuid,
    pub name: String,
    pub base: Uuid,
}

impl Sender<'_> {
    pub(crate) async fn send(
        &self,
        target: Target,
        content: Vec<u8>,
    ) -> Result<Committed, SaveTrouble> {
        if content.len() > BLOCK_SIZE {
            self.send_large(target, content).await
        } else {
            self.send_small(target, content).await
        }
    }

    fn actor(&self) -> CommitActor {
        CommitActor {
            account_id: self.owner,
            device_label: self.label.to_owned(),
        }
    }

    /// A file of at most one block.
    async fn send_small(&self, target: Target, content: Vec<u8>) -> Result<Committed, SaveTrouble> {
        let ports = self.ports;
        let staged_key = new_id(ports.clock.as_ref());
        let length = content.len() as u64;
        let hash = (length > 0).then(|| hash_block(&content));
        let body = one_body(Bytes::from(content));
        let staged = match self.scope {
            Some(scope) => {
                let uploads = &ports.shared_uploads;
                uploads
                    .stage_small(scope, staged_key, hash, body, length)
                    .await
            }
            None => {
                let uploads = &ports.uploads;
                uploads
                    .stage_small(self.owner, staged_key, hash, body, length)
                    .await
            }
        };
        staged.map_err(|error| not_sent(&error))?;
        let request = BatchCommit {
            commit_id: new_id(ports.clock.as_ref()),
            entries: vec![BatchEntry {
                staged_key,
                parent_id: target.parent,
                name: target.name,
                base_revision: Some(target.base),
                client_mtime: None,
                client_meta: None,
                import_hint: false,
            }],
        };
        let result = match self.scope {
            Some(scope) => {
                let uploads = &ports.shared_uploads;
                uploads.commit_batch(scope, self.label, request).await
            }
            None => ports.commits.commit_batch(self.actor(), request).await,
        };
        let entry = result
            .map_err(|error| not_committed(&error))?
            .per_entry
            .pop();
        match entry {
            Some(BatchEntryResult::Committed(committed)) => Ok(committed),
            Some(BatchEntryResult::Failed(error)) => Err(refused(&error)),
            None => Err(SaveTrouble::Other),
        }
    }

    /// A larger one, block by block.
    async fn send_large(&self, target: Target, content: Vec<u8>) -> Result<Committed, SaveTrouble> {
        let ports = self.ports;
        let content = Bytes::from(content);
        let request = StartUpload {
            parent_id: target.parent,
            name: target.name.clone(),
            declared_size: i64::try_from(content.len()).map_err(|_| SaveTrouble::Other)?,
            client_key: new_id(ports.clock.as_ref()).to_string(),
            content_hash: None,
            base_revision: Some(target.base),
            client_meta: None,
        };
        let started = match self.scope {
            Some(scope) => ports.shared_uploads.start_upload(scope, request).await,
            None => ports.uploads.start_upload(self.owner, request).await,
        };
        // Without a hash of the whole there is always something to send.
        let StartUploadOutcome::Started(started) = started.map_err(|error| not_sent(&error))?
        else {
            return Err(SaveTrouble::Other);
        };
        let upload = started.upload_id;
        let sent = self.fill(upload, target, content).await;
        if sent.is_err() {
            // Left open, it would keep its space, and a few of them would stop every further save.
            let given_up = match self.scope {
                Some(scope) => ports.shared_uploads.abort_upload(scope, upload).await,
                None => ports.uploads.abort_upload(self.owner, upload).await,
            };
            if let Err(error) = given_up {
                log_warn!("a failed save left its upload open", err = &error);
            }
        }
        sent
    }

    async fn fill(
        &self,
        upload: Uuid,
        target: Target,
        content: Bytes,
    ) -> Result<Committed, SaveTrouble> {
        let mut blocklist = Vec::new();
        for (index, at) in (0..content.len()).step_by(BLOCK_SIZE).enumerate() {
            let end = content.len().min(at + BLOCK_SIZE);
            let block = content.slice(at..end);
            let hash = hash_block(&block);
            let index = u32::try_from(index).map_err(|_| SaveTrouble::Other)?;
            self.put_block(upload, index, hash, block)
                .await
                .map_err(|error| not_sent(&error))?;
            blocklist.push(hash);
        }
        let request = CommitUpload {
            upload_id: upload,
            parent_id: target.parent,
            name: target.name,
            base_revision: Some(target.base),
            blocklist,
            client_mtime: None,
            client_meta: None,
            import_hint: false,
        };
        let committed = match self.scope {
            Some(scope) => {
                let uploads = &self.ports.shared_uploads;
                uploads.commit_upload(scope, self.label, request).await
            }
            None => {
                self.ports
                    .commits
                    .commit_upload(self.actor(), request)
                    .await
            }
        };
        committed.map_err(|error| not_committed(&error))
    }

    async fn put_block(
        &self,
        upload: Uuid,
        index: u32,
        hash: Hash32,
        block: Bytes,
    ) -> Result<(), UploadError> {
        let length = block.len() as u64;
        let body = one_body(block);
        match self.scope {
            Some(scope) => {
                let uploads = &self.ports.shared_uploads;
                uploads
                    .put_block(scope, upload, index, hash, body, length)
                    .await
            }
            None => {
                let uploads = &self.ports.uploads;
                uploads
                    .put_block(self.owner, upload, index, hash, body, length)
                    .await
            }
        }
        .map(drop)
    }
}

fn one_body(content: Bytes) -> ByteStream {
    Box::pin(stream::iter([Ok(content)]))
}

fn not_sent(error: &UploadError) -> SaveTrouble {
    match error {
        UploadError::QuotaExceeded | UploadError::FreeSpaceFloor | UploadError::StorageFull => {
            SaveTrouble::NoSpace
        }
        error => trouble("the content was not staged", error),
    }
}

fn not_committed(error: &CommitServiceError) -> SaveTrouble {
    trouble("the save was not committed", error)
}

fn refused(error: &EntryError) -> SaveTrouble {
    match error {
        EntryError::EffectFailed(sc_error::ErrorCode::QuotaExceeded) => SaveTrouble::NoSpace,
        other => {
            let error: Box<dyn Error> = format!("{other:?}").into();
            trouble("the save was refused", error.as_ref())
        }
    }
}
