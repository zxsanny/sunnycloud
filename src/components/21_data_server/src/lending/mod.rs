//! Computers of family members that lend disk space, on the main server (AZ-4739, decisions D67 to D70). A person who may
//! lend adds a computer and gets a one-time join code; the computer exchanges it for its own token; the person or an
//! administrator removes it. A join gives nothing else: no key, no database login. Codes and tokens are stored only as
//! SHA-256 hashes, and every change is audited with ids only.
//!
//! A removed computer keeps its row and its token hash, so its next contact can still be answered with the order to
//! erase everything; one that never joined holds nothing and is deleted.

mod auth;
mod repo;

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    AccountLifecycleHook, Actor, AddedStorageMachine, EpochAdmin, EraseProgress,
    JoinedStorageMachine, LendingError, LentPool, LentSpace, LentTally, LifecycleError, OwnLending,
    Principal, PrincipalKind, StorageLending, StorageMachineState, StorageMachineView, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_clock::{Clock, Timestamp};
use sc_db::{Db, DbTx};
use sc_ids::{TokenKind, new_id, new_token, sha256_token};
use sc_observability::{Counter, Metrics, NoLabels, ObsError, log_warn};
use uuid::Uuid;

use crate::lent::pool::added;
use crate::lent::{pool_repo, step_repo};
use crate::{admin, credential, fault};

pub use auth::MainMachineAuthenticator;

/// How long a join code works.
pub const DEFAULT_MACHINE_CODE_TTL: Duration = Duration::from_secs(15 * 60);

/// The most computers one person may have at a time, waiting ones included.
pub const MAX_MACHINES_PER_PERSON: i64 = 20;

/// The longest name a computer may have (the table's check).
const MAX_NAME_CHARS: usize = 100;

pub struct LendingMetrics {
    join_refusals: Counter<NoLabels>,
}

impl LendingMetrics {
    pub fn register(metrics: &Metrics) -> Result<LendingMetrics, ObsError> {
        let join_refusals = metrics.counter::<NoLabels>("storage_machine_join_refusals_total")?;
        join_refusals.inc_by(NoLabels, 0);
        Ok(LendingMetrics { join_refusals })
    }

    /// The refusals counted since start.
    pub fn join_refusals(&self) -> u64 {
        self.join_refusals.get(NoLabels)
    }
}

pub struct MainLending {
    db: Db,
    audit: AuditWriter,
    clock: Arc<dyn Clock>,
    epoch: Arc<dyn EpochAdmin>,
    metrics: Arc<LendingMetrics>,
}

impl MainLending {
    /// `epoch` gives the database epoch a join is bound to: computers that joined before a restore must join again.
    pub fn new(
        db: Db,
        audit: AuditWriter,
        clock: Arc<dyn Clock>,
        epoch: Arc<dyn EpochAdmin>,
        metrics: Arc<LendingMetrics>,
    ) -> Self {
        MainLending {
            db,
            audit,
            clock,
            epoch,
            metrics,
        }
    }

    fn refused(&self) -> LendingError {
        self.note_refused_join();
        LendingError::JoinRefused
    }

    async fn db_epoch(&self) -> Result<i64, LendingError> {
        Ok(self
            .epoch
            .marker_status()
            .await
            .map_err(|error| failed("database epoch not read", error))?
            .db_epoch)
    }

    async fn views(&self, owner: Option<Uuid>) -> Result<Vec<StorageMachineView>, LendingError> {
        let db_epoch = self.db_epoch().await?;
        repo::list(&self.db, owner)
            .await
            .map_err(|error| failed("lent computers not listed", error))?
            .into_iter()
            .map(|row| view(row, db_epoch))
            .collect()
    }

    /// `owner` limits the removal to that person's computers.
    async fn take_away(
        &self,
        machine_id: Uuid,
        owner: Option<Uuid>,
        event: AuditEvent,
    ) -> Result<(), LendingError> {
        let removed = repo::remove(
            &self.db,
            &self.audit,
            (machine_id, owner),
            self.clock.now_utc(),
            event,
        )
        .await
        .map_err(|error| failed("lent computer not removed", error))?;
        if removed {
            Ok(())
        } else {
            Err(LendingError::NotFound)
        }
    }
}

#[async_trait]
impl StorageLending for MainLending {
    async fn add(
        &self,
        person: &Principal,
        name: &str,
    ) -> Result<AddedStorageMachine, LendingError> {
        check_session(person)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(LendingError::InvalidName);
        }
        let id = new_id(self.clock.as_ref());
        let join_code = new_token(TokenKind::StorageMachineJoinCode)
            .map_err(|error| failed("join code not made", error))?;
        let added_at = self.clock.now_utc();
        let join_code_expires_at =
            added_at
                .checked_add(DEFAULT_MACHINE_CODE_TTL)
                .ok_or_else(|| {
                    LendingError::Unexpected(fault::event("join code expiry out of range", None))
                })?;
        let code_hash = sha256_token(join_code.expose());
        let row = repo::NewMachine {
            id,
            account_id: person.account_id,
            name,
            added_at,
            code_hash: code_hash.as_bytes(),
            expires_at: join_code_expires_at,
        };
        let event = by_person(person, id, "storage_machine_added");
        match repo::add(&self.db, &self.audit, &row, event)
            .await
            .map_err(|error| failed("lent computer not added", error))?
        {
            repo::Added::Yes => Ok(AddedStorageMachine {
                id,
                join_code,
                join_code_expires_at,
            }),
            repo::Added::NotAllowed => Err(LendingError::Forbidden),
            repo::Added::TooMany => Err(LendingError::TooMany),
        }
    }

    async fn join(&self, join_code: &str) -> Result<JoinedStorageMachine, LendingError> {
        let prefix = TokenKind::StorageMachineJoinCode.prefix();
        let Some(code_hash) = credential::hash_of(join_code, prefix) else {
            return Err(self.refused());
        };
        let epoch = self.db_epoch().await?;
        let token = new_token(TokenKind::StorageMachineToken)
            .map_err(|error| failed("token not made", error))?;
        let token_hash = sha256_token(token.expose());
        let joined = repo::join(
            &self.db,
            &self.audit,
            &repo::Join {
                code_hash: code_hash.as_bytes(),
                token_hash: token_hash.as_bytes(),
                at: self.clock.now_utc(),
                epoch,
            },
            |id| AuditEvent {
                subject: Some(machine(id)),
                detail: AuditDetail::new().with_code("action", "storage_machine_joined"),
                ..AuditEvent::new(AuditEventKind::AdminAction)
            },
        )
        .await
        .map_err(|error| failed("join not stored", error))?;
        match joined {
            Some(id) => Ok(JoinedStorageMachine { id, token }),
            None => Err(self.refused()),
        }
    }

    fn note_refused_join(&self) {
        self.metrics.join_refusals.inc(NoLabels);
        log_warn!("storage machine join refused");
    }

    async fn own(&self, person: &Principal) -> Result<OwnLending, LendingError> {
        check_session(person)?;
        let may_lend = repo::may_lend(&self.db, person.account_id)
            .await
            .map_err(|error| failed("permission to lend not read", error))?;
        Ok(OwnLending {
            may_lend,
            machines: self.views(Some(person.account_id)).await?,
        })
    }

    async fn remove_own(&self, person: &Principal, machine_id: Uuid) -> Result<(), LendingError> {
        check_session(person)?;
        let event = by_person(person, machine_id, "storage_machine_removed");
        self.take_away(machine_id, Some(person.account_id), event)
            .await
    }

    async fn all(&self, actor: &Actor) -> Result<Vec<StorageMachineView>, LendingError> {
        check_admin(actor)?;
        self.views(None).await
    }

    async fn pool(&self, actor: &Actor) -> Result<LentPool, LendingError> {
        check_admin(actor)?;
        let epoch = self.db_epoch().await?;
        let lent = pool_repo::lent(&self.db, epoch, self.clock.now_utc())
            .await
            .map_err(|error| failed("lent space not measured", error))?;
        Ok(LentPool {
            added_bytes: added(&lent).unsigned_abs(),
            moved_files: lent.moved_files.unsigned_abs(),
            moved_bytes: lent.moved_out.unsigned_abs(),
        })
    }

    async fn remove(&self, actor: &Actor, machine_id: Uuid) -> Result<(), LendingError> {
        check_admin(actor)?;
        let event = by_admin(actor, machine(machine_id), "storage_machine_removed");
        self.take_away(machine_id, None, event).await
    }

    async fn allowed(&self, actor: &Actor) -> Result<Vec<Uuid>, LendingError> {
        check_admin(actor)?;
        repo::allowed(&self.db)
            .await
            .map_err(|error| failed("permissions to lend not listed", error))
    }

    async fn allow(
        &self,
        actor: &Actor,
        account: Uuid,
        may_lend: bool,
    ) -> Result<(), LendingError> {
        check_admin(actor)?;
        let subject = SubjectRef {
            subject_type: "account",
            id: account,
        };
        let action = if may_lend {
            "storage_lending_allowed"
        } else {
            "storage_lending_stopped"
        };
        let known = repo::allow(
            &self.db,
            &self.audit,
            (account, may_lend),
            by_admin(actor, subject, action),
        )
        .await
        .map_err(|error| failed("permission to lend not changed", error))?;
        if known {
            Ok(())
        } else {
            Err(LendingError::NotFound)
        }
    }
}

#[async_trait]
impl AccountLifecycleHook for MainLending {
    /// An invited person, and the first administrator, may lend at once (D70).
    async fn initialize(&self, tx: &mut DbTx, account: Uuid) -> Result<(), LifecycleError> {
        repo::set_permission(tx, account, true)
            .await
            .map(drop)
            .map_err(|error| LifecycleError::Unexpected(Box::new(error)))
    }

    /// Nobody invited this person: they lend after an administrator allows it (D70).
    async fn initialize_signed_up(
        &self,
        tx: &mut DbTx,
        account: Uuid,
    ) -> Result<(), LifecycleError> {
        repo::set_permission(tx, account, false)
            .await
            .map(drop)
            .map_err(|error| LifecycleError::Unexpected(Box::new(error)))
    }

    /// The person's computers are removed, so each is told to erase everything at its next contact, and the copies of
    /// the person's files on other computers are ordered erased.
    async fn erase_batch(
        &self,
        account: Uuid,
        _limit: u32,
    ) -> Result<EraseProgress, LifecycleError> {
        let now = self.clock.now_utc();
        repo::remove_all_of(&self.db, account, now)
            .await
            .map_err(|error| LifecycleError::Unexpected(Box::new(error)))?;
        step_repo::erase_account(&self.db, account, now)
            .await
            .map_err(|error| LifecycleError::Unexpected(Box::new(error)))?;
        Ok(EraseProgress { remaining: 0 })
    }
}

/// A device token never changes who holds the family's copies, whatever its account.
fn check_session(person: &Principal) -> Result<(), LendingError> {
    if person.kind == PrincipalKind::Session {
        Ok(())
    } else {
        Err(LendingError::Forbidden)
    }
}

fn check_admin(actor: &Actor) -> Result<(), LendingError> {
    if admin::may_administer(actor) {
        Ok(())
    } else {
        Err(LendingError::Forbidden)
    }
}

fn machine(id: Uuid) -> SubjectRef {
    SubjectRef {
        subject_type: "storage_machine",
        id,
    }
}

fn by_person(person: &Principal, id: Uuid, action: &'static str) -> AuditEvent {
    AuditEvent {
        actor_account_id: Some(person.account_id),
        actor_session_id: Some(person.session_or_device_id),
        subject: Some(machine(id)),
        detail: AuditDetail::new().with_code("action", action),
        ..AuditEvent::new(AuditEventKind::AdminAction)
    }
}

fn by_admin(actor: &Actor, subject: SubjectRef, action: &'static str) -> AuditEvent {
    let (account, session) = admin::audit_actor(actor);
    AuditEvent {
        actor_account_id: account,
        actor_session_id: session,
        subject: Some(subject),
        detail: AuditDetail::new().with_code("action", action),
        ..AuditEvent::new(AuditEventKind::AdminAction)
    }
}

/// The table's check keeps the figures at 0 or more.
fn space(row: &repo::ListedRow) -> Option<LentSpace> {
    Some(LentSpace {
        limit: row.limit_bytes?.unsigned_abs(),
        used: row.used_bytes?.unsigned_abs(),
        free: row.free_bytes?.unsigned_abs(),
    })
}

fn view(row: repo::ListedRow, db_epoch: i64) -> Result<StorageMachineView, LendingError> {
    let state = match row.state.as_str() {
        "waiting_for_join" => StorageMachineState::WaitingForJoin,
        "joined" => StorageMachineState::Joined,
        "removed" => StorageMachineState::Removed,
        _ => {
            return Err(LendingError::Unexpected(fault::event(
                "unknown storage machine state",
                None,
            )));
        }
    };
    let space = space(&row);
    Ok(StorageMachineView {
        id: row.id,
        account_id: row.account_id,
        name: row.name,
        state,
        added_at: Timestamp::from_unix_micros(row.added_at),
        joined_at: row.joined_at.map(Timestamp::from_unix_micros),
        removed_at: row.removed_at.map(Timestamp::from_unix_micros),
        last_contact_at: row.last_contact_at.map(Timestamp::from_unix_micros),
        needs_new_join: state == StorageMachineState::Joined
            && row.epoch_at_join.is_none_or(|joined| joined < db_epoch),
        space,
        copies: LentTally {
            files: row.files.unsigned_abs(),
            proven_files: row.proven_files.unsigned_abs(),
            proven_bytes: row.proven_bytes.unsigned_abs(),
            giving_back: row.giving_back.unsigned_abs(),
        },
    })
}

fn failed<E>(what: &'static str, error: E) -> LendingError
where
    E: std::error::Error + Send + Sync + 'static,
{
    LendingError::Unexpected(fault::caused(what, None, error))
}
