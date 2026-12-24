//! Upload links on the way in (ADR-027): the scope a visitor's request gets, and the guard that 03 calls inside a
//! write. The link is read anew by every request and again under the owner's account lock, so a revoke or the expiry
//! ends it at once.

use std::net::IpAddr;
use std::sync::Arc;

use contracts::{
    AccessGrant, OpenUploads, PublicShareError, ReceivedFile, ShareOpen, UploadLinkError,
    UploadLinkGuard, UploadLinkScope, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_clock::Clock;
use sc_db::DbTx;
use sc_ids::RawToken;

use crate::service::{PgShareService, SHARE_LINK};
use crate::share_repo;

/// Empty files have no size, so the byte limit alone would let a stranger add them without end.
const MAX_FILES: i64 = 10_000;

impl PgShareService {
    /// `PublicShareService::authorize_upload`, with the reads, the grant rule and the counting of `open`.
    pub(crate) async fn authorize_link_upload(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
    ) -> Result<UploadLinkScope, PublicShareError> {
        let (link, open) = self.look_up(token, grant, client_ip).await?;
        match (link, open) {
            (Some(link), ShareOpen::Upload { .. }) => Ok(UploadLinkScope {
                link_id: link.id,
                owner: link.account_id,
                folder: link.node_id,
                expires_at: link.expires_at,
                client_ip: client_ip.to_canonical(),
            }),
            (_, ShareOpen::PasswordRequired) => Err(PublicShareError::PasswordRequired),
            _ => Err(PublicShareError::NotFound),
        }
    }
}

pub struct PgUploadLinkGuard {
    clock: Arc<dyn Clock>,
    audit: AuditWriter,
}

impl PgUploadLinkGuard {
    pub fn new(clock: Arc<dyn Clock>, audit: AuditWriter) -> Self {
        PgUploadLinkGuard { clock, audit }
    }
}

#[async_trait]
impl UploadLinkGuard for PgUploadLinkGuard {
    async fn hold(&self, tx: &mut DbTx, scope: &UploadLinkScope) -> Result<(), UploadLinkError> {
        tx.advisory_lock_account(scope.owner)
            .await
            .map_err(unexpected)?;
        let now = self.clock.now_utc();
        if share_repo::takes_files(tx, scope.owner, scope.link_id, now)
            .await
            .map_err(unexpected)?
        {
            Ok(())
        } else {
            Err(UploadLinkError::Ended)
        }
    }

    async fn check_room(
        &self,
        tx: &mut DbTx,
        scope: &UploadLinkScope,
        open: OpenUploads,
        size: i64,
    ) -> Result<(), UploadLinkError> {
        let link = share_repo::received(tx, scope.owner, scope.link_id)
            .await
            .map_err(unexpected)?
            .ok_or(UploadLinkError::Ended)?;
        let files = i64::from(link.received_files).saturating_add(open.files);
        let left = link.bytes_left().saturating_sub(open.bytes);
        if size > left || files >= MAX_FILES {
            return Err(UploadLinkError::Full);
        }
        Ok(())
    }

    async fn received(
        &self,
        tx: &mut DbTx,
        scope: &UploadLinkScope,
        file: ReceivedFile,
    ) -> Result<(), UploadLinkError> {
        share_repo::add_received(tx, scope.owner, scope.link_id, file.size)
            .await
            .map_err(unexpected)?;
        let event = AuditEvent {
            subject: Some(SubjectRef {
                subject_type: SHARE_LINK,
                id: scope.link_id,
            }),
            ip: Some(scope.client_ip),
            detail: AuditDetail::new()
                .with_id("account_id", scope.owner)
                .with_id("node_id", file.node_id)
                .with_id("revision_id", file.revision_id),
            ..AuditEvent::new(AuditEventKind::FileReceived)
        };
        self.audit.record_in(tx, event).await.map_err(unexpected)
    }
}

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> UploadLinkError {
    UploadLinkError::Unexpected(Box::new(error))
}
