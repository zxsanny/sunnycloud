//! Sharing with users (ADR-020, contract `user_shares.md`): an owner lets another user of the server view or edit
//! one file or folder in place.

use async_trait::async_trait;
use sc_clock::Timestamp;
use sc_db::DbTx;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;
use crate::tree::NodeView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareRole {
    Viewer,
    Editor,
}

/// What one open share allows: `member` acts in the tree of `owner`, on `top` and the items below it. The database
/// policies run as the owner and do not limit the member, so the tree checks every item against this value.
///
/// The fields are private: production code gets a scope only from `UserShareService::open`
/// (`scripts/ci/check-db-gates.sh` lists the callers of `from_share`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedScope {
    share_id: Uuid,
    owner: Uuid,
    member: Uuid,
    top: Uuid,
    role: ShareRole,
}

impl SharedScope {
    /// The scope of a stored share that belongs to `member`.
    pub fn from_share(
        share_id: Uuid,
        owner: Uuid,
        member: Uuid,
        top: Uuid,
        role: ShareRole,
    ) -> Self {
        SharedScope {
            share_id,
            owner,
            member,
            top,
            role,
        }
    }

    pub fn share_id(&self) -> Uuid {
        self.share_id
    }

    /// The account whose tree holds the item.
    pub fn owner(&self) -> Uuid {
        self.owner
    }

    /// The user who acts.
    pub fn member(&self) -> Uuid {
        self.member
    }

    /// The shared file or folder.
    pub fn top(&self) -> Uuid {
        self.top
    }

    pub fn role(&self) -> ShareRole {
        self.role
    }
}

/// What became of the mail that tells a person about a vault shared with them (AZ-4758).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareEmail {
    /// Not a vault, not a new share, or the server has no mail account.
    NotDue,
    /// The mail server took it.
    Sent,
    /// It was refused, the owner sent too many, or no address of the person is known.
    NotSent,
}

/// A person with access to an item, as the owner sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareMember {
    pub member_id: Uuid,
    pub name: String,
    /// As in `Person`.
    pub joined_at: Option<Timestamp>,
    pub role: ShareRole,
    pub created_at: Timestamp,
}

/// An item shared with the caller. `item.parent_id` is always `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedShare {
    pub share_id: Uuid,
    pub owner_id: Uuid,
    pub owner_name: String,
    pub role: ShareRole,
    pub created_at: Timestamp,
    pub item: NodeView,
}

#[derive(Debug, Error)]
pub enum UserShareError {
    /// The node is gone, belongs to another account or never existed.
    #[error("target not found")]
    TargetNotFound,
    /// The owner's top folder, or a node in a vault other than its root (ADR-021).
    #[error("target not shareable")]
    TargetNotShareable,
    /// Unknown, not active, or the owner.
    #[error("member not found")]
    MemberNotFound,
    /// One answer for an unknown, foreign or ended share and for an owner who is not active.
    #[error("not found")]
    NotFound,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Shares between users; session-only at the HTTP boundary.
#[async_trait]
pub trait UserShareService: Send + Sync {
    /// Creates the share, or changes the role of the existing one. A new share of a vault is told to the member by
    /// mail; the share stands whatever becomes of the mail.
    async fn grant(
        &self,
        owner: Uuid,
        node_id: Uuid,
        member: Uuid,
        role: ShareRole,
    ) -> Result<ShareEmail, UserShareError>;

    /// Oldest first; none for an unknown or foreign node.
    async fn list(&self, owner: Uuid, node_id: Uuid) -> Result<Vec<ShareMember>, UserShareError>;

    /// Idempotent. A write of the member either committed before this returns or is refused.
    async fn end(&self, owner: Uuid, node_id: Uuid, member: Uuid) -> Result<(), UserShareError>;

    /// The member gives the share up. Idempotent: an unknown or foreign share changes nothing.
    async fn leave(&self, member: Uuid, share_id: Uuid) -> Result<(), UserShareError>;

    /// Shares of live items of active owners, newest first.
    async fn received(&self, member: Uuid) -> Result<Vec<ReceivedShare>, UserShareError>;

    /// Read from the database on every call.
    async fn open(&self, member: Uuid, share_id: Uuid) -> Result<SharedScope, UserShareError>;
}

#[derive(Debug, Error)]
pub enum ShareGuardError {
    /// The share was ended after its scope was opened.
    #[error("share ended")]
    Ended,
    /// The member may only view now.
    #[error("read only")]
    ReadOnly,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Whether a node has a user share. 20 asks it inside vault creation, after 02 locked the folder `FOR UPDATE`: a grant
/// on that folder waits for the lock (its foreign key reads the row), and a grant that committed before is seen. So a
/// shared folder never becomes a vault root that its members would reach without the owner sharing the vault (ADR-021).
#[async_trait]
pub trait NodeShares: Send + Sync {
    async fn is_shared(
        &self,
        tx: &mut DbTx,
        owner: Uuid,
        node: Uuid,
        now: Timestamp,
    ) -> Result<bool, Fault>;
}

/// Holds a share for the length of a write. 02 calls it in the write's transaction, which runs in the owner's scope.
#[async_trait]
pub trait ShareGuard: Send + Sync {
    /// Takes the owner's account lock until the transaction ends, then reads the share as it is now. The owner's call that
    /// ends the share or lowers the role does so at once and then waits for this lock, so it returns after the one write
    /// that had read the share before. Call it before any other lock than the account rows.
    async fn hold_for_write(
        &self,
        tx: &mut DbTx,
        scope: &SharedScope,
    ) -> Result<(), ShareGuardError>;
}
