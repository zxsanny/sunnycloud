//! `UserShareService` over `node_shares` and the `ShareGuard` that 02 calls inside a member's write (ADR-020,
//! contract `user_shares.md`). Every grant, role change and end writes its audit event in the same transaction, ids
//! and the role only.

use std::collections::HashMap;
use std::sync::Arc;

use contracts::{
    AccountGuard, AccountGuardError, Fault, NodeSelector, NodeShares, NodeState, NodeView,
    PeopleDirectory, PeopleError, Person, ReceivedShare, ShareEmail, ShareGuard, ShareGuardError,
    ShareMember, ShareRole, SharedScope, SharedTree, TreeReader, TreeReaderError, UserShareError,
    UserShareService, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_clock::{Clock, Timestamp};
use sc_db::{Db, DbError, DbTx, RunError, Scope};
use sc_ids::new_id;
use thiserror::Error;
use uuid::Uuid;

use crate::error::TxError;
use crate::member_repo::{self, StoredShare};
use crate::vault_mail::{ShareMail, SharedVault};

const USER_SHARE: &str = "user_share";

pub struct PgUserShareService {
    db: Db,
    clock: Arc<dyn Clock>,
    accounts: Arc<dyn AccountGuard>,
    people: Arc<dyn PeopleDirectory>,
    tree: Arc<dyn TreeReader>,
    shared_tree: Arc<dyn SharedTree>,
    audit: AuditWriter,
    /// `None`: the server has no mail account.
    mail: Option<ShareMail>,
}

impl PgUserShareService {
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        accounts: Arc<dyn AccountGuard>,
        people: Arc<dyn PeopleDirectory>,
        tree: Arc<dyn TreeReader>,
        shared_tree: Arc<dyn SharedTree>,
        audit: AuditWriter,
    ) -> Self {
        PgUserShareService {
            db,
            clock,
            accounts,
            people,
            tree,
            shared_tree,
            audit,
            mail: None,
        }
    }

    #[must_use]
    pub fn with_mail(mut self, mail: Option<ShareMail>) -> Self {
        self.mail = mail;
        self
    }

    /// A live node of the owner other than the top folder, outside every vault or the root of one (ADR-021): a part
    /// of a vault would hand over the whole vault's key.
    async fn check_target(&self, owner: Uuid, node_id: Uuid) -> Result<NodeView, UserShareError> {
        let node = self.live_node(owner, node_id).await?;
        let Some(parent_id) = node.parent_id else {
            return Err(UserShareError::TargetNotShareable);
        };
        if node.vault && self.live_node(owner, parent_id).await?.vault {
            return Err(UserShareError::TargetNotShareable);
        }
        Ok(node)
    }

    async fn live_node(&self, owner: Uuid, node_id: Uuid) -> Result<NodeView, UserShareError> {
        match self.tree.get_node(owner, NodeSelector::Id(node_id)).await {
            Ok(node) if node.state != NodeState::Live => Err(UserShareError::TargetNotFound),
            Ok(node) => Ok(node),
            Err(TreeReaderError::NotFound) => Err(UserShareError::TargetNotFound),
            Err(other) => Err(unexpected(other)),
        }
    }

    async fn people(
        &self,
        caller: Uuid,
        ids: Vec<Uuid>,
    ) -> Result<HashMap<Uuid, Person>, UserShareError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let people = self
            .people
            .describe(caller, &ids)
            .await
            .map_err(|PeopleError::Unexpected(fault)| UserShareError::Unexpected(fault))?;
        Ok(people
            .into_iter()
            .map(|person| (person.id, person))
            .collect())
    }
}

impl PgUserShareService {
    /// Tells the member about the vault. The share is stored already, so nothing here fails the call.
    async fn tell(&self, mail: &ShareMail, share: &StoredShare, vault: &str) -> ShareEmail {
        let (address, people) = match (
            self.people.mail_address(share.member).await,
            self.people(share.owner, vec![share.owner, share.member])
                .await,
        ) {
            (Ok(Some(address)), Ok(people)) => (address, people),
            (Ok(None), _) => return ShareEmail::NotSent,
            (Err(error), _) => {
                tracing::warn!(share_id = %share.id, %error, "share mail: no address could be read");
                return ShareEmail::NotSent;
            }
            (_, Err(error)) => {
                tracing::warn!(share_id = %share.id, %error, "share mail: no names could be read");
                return ShareEmail::NotSent;
            }
        };
        let name = |id: Uuid| people.get(&id).map_or("", |person| person.name.as_str());
        let shared = SharedVault {
            share_id: share.id,
            owner: name(share.owner),
            member: name(share.member),
            vault,
            role: share.role,
        };
        if mail.send(share.owner, address, &shared).await {
            ShareEmail::Sent
        } else {
            ShareEmail::NotSent
        }
    }
}

/// `ShareCreated` stands for a new share and for a changed role: the detail holds the role that applies from now on.
fn share_event(
    kind: AuditEventKind,
    actor: Uuid,
    share_id: Uuid,
    node_id: Uuid,
    member: Uuid,
) -> AuditEvent {
    AuditEvent {
        actor_account_id: Some(actor),
        subject: Some(SubjectRef {
            subject_type: USER_SHARE,
            id: share_id,
        }),
        detail: AuditDetail::new()
            .with_id("node_id", node_id)
            .with_id("member_id", member),
        ..AuditEvent::new(kind)
    }
}

#[derive(Debug, Error)]
enum GrantError {
    #[error(transparent)]
    Tx(#[from] TxError),
    #[error("member not active")]
    MemberNotActive,
    #[error(transparent)]
    Guard(AccountGuardError),
}

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> UserShareError {
    UserShareError::Unexpected(Box::new(error))
}

fn run_unexpected<E: std::error::Error + Send + Sync + 'static>(
    error: RunError<E>,
) -> UserShareError {
    match error {
        RunError::Closure(inner) => unexpected(inner),
        RunError::Db(db) => unexpected(db),
    }
}

impl PgUserShareService {
    /// Returns when the write that holds the owner's account lock has ended. Called after a share was ended or lowered:
    /// that write may have read the share before, and every later one reads it as it is now (`hold_for_write`).
    async fn running_write_ended(&self, owner: Uuid) -> Result<(), UserShareError> {
        self.db
            .run(Scope::Account(owner), async |tx| {
                tx.advisory_lock_account(owner).await
            })
            .await
            .map_err(run_unexpected)
    }
}

#[async_trait]
impl UserShareService for PgUserShareService {
    async fn grant(
        &self,
        owner: Uuid,
        node_id: Uuid,
        member: Uuid,
        role: ShareRole,
    ) -> Result<ShareEmail, UserShareError> {
        if member == owner {
            return Err(UserShareError::MemberNotFound);
        }
        let node = self.check_target(owner, node_id).await?;
        let share = StoredShare {
            id: new_id(self.clock.as_ref()),
            owner,
            node_id,
            member,
            role,
            created_at: self.clock.now_utc(),
        };
        let stored = self
            .db
            .run(Scope::Account(owner), async |tx| {
                // Both accounts stay active until this commits, so an account erase cannot miss the new row.
                self.accounts
                    .ensure_active(tx, owner)
                    .await
                    .map_err(GrantError::Guard)?;
                self.accounts
                    .ensure_active(tx, member)
                    .await
                    .map_err(|error| match error {
                        AccountGuardError::AccountNotActive => GrantError::MemberNotActive,
                        other => GrantError::Guard(other),
                    })?;
                let changed = member_repo::grant(tx, &share)
                    .await
                    .map_err(TxError::from)?;
                if let Some(id) = changed {
                    let mut event =
                        share_event(AuditEventKind::ShareCreated, owner, id, node_id, member);
                    event.detail = event.detail.with_code("role", member_repo::role_code(role));
                    self.audit
                        .record_in(tx, event)
                        .await
                        .map_err(TxError::from)?;
                }
                // The id of an older share stays, so this one is new only under its own.
                Ok::<_, GrantError>(changed == Some(share.id))
            })
            .await;
        match stored {
            Ok(new) => {
                if role == ShareRole::Viewer {
                    self.running_write_ended(owner).await?;
                }
                match &self.mail {
                    Some(mail) if new && node.vault => {
                        Ok(self.tell(mail, &share, &node.name).await)
                    }
                    _ => Ok(ShareEmail::NotDue),
                }
            }
            Err(RunError::Closure(GrantError::MemberNotActive)) => {
                Err(UserShareError::MemberNotFound)
            }
            // The node was purged between the check and the insert: the composite foreign key refuses it.
            Err(RunError::Closure(GrantError::Tx(TxError::Db(DbError::ForeignKeyViolation)))) => {
                Err(UserShareError::TargetNotFound)
            }
            Err(other) => Err(run_unexpected(other)),
        }
    }

    async fn list(&self, owner: Uuid, node_id: Uuid) -> Result<Vec<ShareMember>, UserShareError> {
        let shares = self
            .db
            .run(Scope::Account(owner), async |tx| {
                member_repo::of_node(tx, owner, node_id).await
            })
            .await
            .map_err(run_unexpected)?;
        let mut people = self
            .people(owner, shares.iter().map(|share| share.member).collect())
            .await?;
        Ok(shares
            .into_iter()
            .filter_map(|share| {
                let person = people.remove(&share.member)?;
                Some(ShareMember {
                    member_id: share.member,
                    name: person.name,
                    joined_at: person.joined_at,
                    role: share.role,
                    created_at: share.created_at,
                })
            })
            .collect())
    }

    async fn end(&self, owner: Uuid, node_id: Uuid, member: Uuid) -> Result<(), UserShareError> {
        self.db
            .run(Scope::Account(owner), async |tx| {
                if let Some(id) = member_repo::end(tx, owner, node_id, member).await? {
                    let event =
                        share_event(AuditEventKind::ShareRevoked, owner, id, node_id, member);
                    self.audit.record_in(tx, event).await?;
                }
                Ok::<_, TxError>(())
            })
            .await
            .map_err(run_unexpected)?;
        // Also when nothing was deleted: the call may repeat one whose wait failed.
        self.running_write_ended(owner).await
    }

    async fn leave(&self, member: Uuid, share_id: Uuid) -> Result<(), UserShareError> {
        self.db
            .run(Scope::Account(member), async |tx| {
                if let Some(node_id) = member_repo::leave(tx, member, share_id).await? {
                    let event = share_event(
                        AuditEventKind::ShareRevoked,
                        member,
                        share_id,
                        node_id,
                        member,
                    );
                    self.audit.record_in(tx, event).await?;
                }
                Ok::<_, TxError>(())
            })
            .await
            .map_err(run_unexpected)
    }

    async fn received(&self, member: Uuid) -> Result<Vec<ReceivedShare>, UserShareError> {
        let shares = self
            .db
            .run(Scope::Account(member), async |tx| {
                member_repo::of_member(tx, member).await
            })
            .await
            .map_err(run_unexpected)?;
        if shares.is_empty() {
            return Ok(Vec::new());
        }
        let tops: Vec<(Uuid, Uuid)> = shares
            .iter()
            .map(|share| (share.owner, share.node_id))
            .collect();
        let items = self
            .shared_tree
            .live_tops(&tops)
            .await
            .map_err(unexpected)?;
        let mut items: HashMap<Uuid, _> = items.into_iter().map(|item| (item.id, item)).collect();
        let mut owners: Vec<Uuid> = shares.iter().map(|share| share.owner).collect();
        owners.sort_unstable();
        owners.dedup();
        let owners = self.people(member, owners).await?;
        Ok(shares
            .into_iter()
            .filter_map(|share| {
                let owner = owners.get(&share.owner).filter(|owner| owner.active)?;
                Some(ReceivedShare {
                    share_id: share.id,
                    owner_id: share.owner,
                    owner_name: owner.name.clone(),
                    role: share.role,
                    created_at: share.created_at,
                    item: items.remove(&share.node_id)?,
                })
            })
            .collect())
    }

    async fn open(&self, member: Uuid, share_id: Uuid) -> Result<SharedScope, UserShareError> {
        let share = self
            .db
            .run(Scope::Account(member), async |tx| {
                member_repo::open(tx, member, share_id).await
            })
            .await
            .map_err(run_unexpected)?
            .ok_or(UserShareError::NotFound)?;
        let owners = self.people(member, vec![share.owner]).await?;
        if !owners.get(&share.owner).is_some_and(|owner| owner.active) {
            return Err(UserShareError::NotFound);
        }
        Ok(SharedScope::from_share(
            share.id,
            share.owner,
            share.member,
            share.node_id,
            share.role,
        ))
    }
}

/// The guard alone, without the service's ports: 02 holds it, and the service holds a port of 02. It also answers
/// 20's `NodeShares` question in vault creation.
#[derive(Debug, Clone, Copy, Default)]
pub struct PgShareGuard;

#[async_trait]
impl ShareGuard for PgShareGuard {
    async fn hold_for_write(
        &self,
        tx: &mut DbTx,
        scope: &SharedScope,
    ) -> Result<(), ShareGuardError> {
        let held = async {
            // The lock first, then the share as it is now: one write at a time has read it, and the owner's call waits
            // for that one after it has ended the share (`running_write_ended`).
            tx.advisory_lock_account(scope.owner()).await?;
            member_repo::hold(
                tx,
                scope.share_id(),
                scope.owner(),
                scope.member(),
                scope.top(),
            )
            .await
        };
        let role = held
            .await
            .map_err(|error| ShareGuardError::Unexpected(Box::new(error)))?;
        match role {
            None => Err(ShareGuardError::Ended),
            Some(ShareRole::Viewer) => Err(ShareGuardError::ReadOnly),
            Some(ShareRole::Editor) => Ok(()),
        }
    }
}

#[async_trait]
impl NodeShares for PgShareGuard {
    async fn is_shared(
        &self,
        tx: &mut DbTx,
        owner: Uuid,
        node: Uuid,
        now: Timestamp,
    ) -> Result<bool, Fault> {
        member_repo::is_shared(tx, owner, node, now)
            .await
            .map_err(|error| Box::new(error) as Fault)
    }
}
