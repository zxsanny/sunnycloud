//! The per-account fake of 06's shares between users.

use contracts::*;
use uuid::Uuid;

use super::gates::Gate;
use crate::harness::recording::RecordingUserShares;

#[contracts::async_trait]
impl UserShareService for Gate<RecordingUserShares> {
    /// A member id names a person, not an object of an account. The matrix mints ids of objects only, so one that
    /// is not the caller's own names no person here.
    async fn grant(
        &self,
        owner: Uuid,
        node_id: Uuid,
        member: Uuid,
        role: ShareRole,
    ) -> Result<ShareEmail, UserShareError> {
        if !self.admit("UserShareService::grant", owner, &[node_id]) {
            return Err(UserShareError::TargetNotFound);
        }
        if !self.admit("UserShareService::grant", owner, &[member]) {
            return Err(UserShareError::MemberNotFound);
        }
        self.inner.grant(owner, node_id, member, role).await
    }

    async fn list(&self, owner: Uuid, node_id: Uuid) -> Result<Vec<ShareMember>, UserShareError> {
        if !self.admit("UserShareService::list", owner, &[node_id]) {
            return Ok(Vec::new());
        }
        self.inner.list(owner, node_id).await
    }

    async fn end(&self, owner: Uuid, node_id: Uuid, member: Uuid) -> Result<(), UserShareError> {
        if !self.admit("UserShareService::end", owner, &[node_id, member]) {
            return Ok(());
        }
        self.inner.end(owner, node_id, member).await
    }

    async fn leave(&self, member: Uuid, share_id: Uuid) -> Result<(), UserShareError> {
        if !self.admit("UserShareService::leave", member, &[share_id]) {
            return Ok(());
        }
        self.inner.leave(member, share_id).await
    }

    async fn received(&self, member: Uuid) -> Result<Vec<ReceivedShare>, UserShareError> {
        self.inner.received(member).await
    }

    async fn open(&self, member: Uuid, share_id: Uuid) -> Result<SharedScope, UserShareError> {
        if !self.admit("UserShareService::open", member, &[share_id]) {
            return Err(UserShareError::NotFound);
        }
        self.inner.open(member, share_id).await
    }
}
