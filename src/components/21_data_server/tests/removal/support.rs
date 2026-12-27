//! What the removal tests add to the copy tests' main server and data servers: the hold ports with settable answers,
//! settings with a threshold of 4 (the default 200 scaled down; the rule is the same), copies made by the real copy
//! engine (so the owners files are the engine's own), and the main server's side of a removal done in its database
//! as its sweeper and account deletion leave it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::{RemovalStepSummary, StoredBlobs as _, async_trait};
use sc_audit::{AuditEvent, AuditEventKind, SubjectRef};
use sc_db::Db;
use sunnycloud_data_server::{
    MainClockSkew, RemovalKeeper, RemovalPorts, RemovalSettings, ReplicaLag,
};
use uuid::Uuid;

use crate::removal::copy_support::{DataServer, Env, data, settings};

pub const DAY: Duration = Duration::from_secs(86_400);

/// The default delay, window and clock limit; a threshold of 4 and pages of 3.
pub fn removal_settings() -> RemovalSettings {
    RemovalSettings {
        threshold: 4,
        page_size: 3,
        ..RemovalSettings::default()
    }
}

/// The replica lag and the main server's clock as the test sets them: current, and the clocks agree.
pub struct Holds {
    behind: AtomicBool,
    skew: Mutex<Option<Duration>>,
}

impl Holds {
    pub fn new() -> Arc<Holds> {
        Arc::new(Holds {
            behind: AtomicBool::new(false),
            skew: Mutex::new(Some(Duration::ZERO)),
        })
    }

    pub fn set_behind(&self, behind: bool) {
        self.behind.store(behind, Ordering::SeqCst);
    }

    pub fn set_skew(&self, skew: Option<Duration>) {
        *self.skew.lock().unwrap_or_else(PoisonError::into_inner) = skew;
    }
}

#[async_trait]
impl ReplicaLag for Holds {
    async fn behind(&self) -> bool {
        self.behind.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl MainClockSkew for Holds {
    async fn skew(&self) -> Option<Duration> {
        *self.skew.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One data server with its hold ports.
pub struct Server {
    pub ds: DataServer,
    pub holds: Arc<Holds>,
}

impl Server {
    pub async fn new(env: &Env, name: &str) -> Server {
        Server {
            ds: env.data_server(name).await,
            holds: Holds::new(),
        }
    }

    /// The keeper of this server as at a (re)start, reading `replica`.
    pub fn keeper_on(&self, env: &Env, replica: Db) -> RemovalKeeper {
        let ports = RemovalPorts {
            stored: self.ds.stored.clone(),
            replica,
            lag: self.holds.clone(),
            main_clock: self.holds.clone(),
            clock: env.clock.clone(),
        };
        RemovalKeeper::new(self.ds.id, &self.ds.book, ports, removal_settings()).expect("keeper")
    }

    pub fn keeper(&self, env: &Env) -> RemovalKeeper {
        self.keeper_on(env, env.api.clone())
    }

    /// Copies every file the main server lists, through the real copy engine.
    pub async fn copy_all(&self, env: &Env) {
        let summary = env
            .engine(&self.ds, settings())
            .copy_step(1_000)
            .await
            .expect("copy step");
        assert_eq!(summary.rejected, 0, "{summary:?}");
    }

    pub async fn holds(&self, blob_id: Uuid) -> bool {
        match self.ds.stored.stored_len(blob_id).await {
            Ok(_) => true,
            Err(contracts::BlobError::BlobMissing) => false,
            Err(error) => panic!("held copy not read: {error}"),
        }
    }

    /// How many of `ids` this server holds.
    pub async fn held_of(&self, ids: &[Uuid]) -> usize {
        let mut held = 0;
        for id in ids {
            held += usize::from(self.holds(*id).await);
        }
        held
    }

    pub fn owners_file(&self, account: Uuid) -> PathBuf {
        self.ds
            .book
            .join(self.ds.id.to_string())
            .join("owners")
            .join(account.to_string())
    }
}

pub async fn step(keeper: &RemovalKeeper) -> RemovalStepSummary {
    keeper.removal_step().await.expect("removal step")
}

/// Another active account.
pub async fn new_account(env: &Env) -> Uuid {
    crate::removal::copy_support::account(&env.db).await
}

/// `count` committed files of `account`, seeded from `seed`.
pub async fn files(env: &Env, account: Uuid, seed: u64, count: u64) -> Vec<Uuid> {
    let mut ids = Vec::new();
    for offset in 0..count {
        ids.push(env.committed_for(account, &data(seed + offset, 1500)).await);
    }
    ids
}

/// The main server's sweeper removed the file's rows (its derived row first).
pub async fn sweep(env: &Env, ids: &[Uuid]) {
    for id in ids {
        env.db
            .admin_exec(&format!(
                "DELETE FROM derived WHERE blob_id = '{id}'; DELETE FROM blobs WHERE id = '{id}'"
            ))
            .await;
    }
}

/// The account is being deleted (its row in state `deleting`).
pub async fn mark_deleting(env: &Env, account: Uuid) {
    env.db
        .admin_exec(&format!(
            "UPDATE accounts SET state = 'deleting' WHERE id = '{account}'"
        ))
        .await;
}

/// The account's rows are gone, as a finished deletion leaves them, without any audit row.
pub async fn drop_account_rows(env: &Env, account: Uuid) {
    env.db
        .admin_exec(&format!(
            "DELETE FROM derived WHERE account_id = '{account}'; DELETE FROM blobs WHERE account_id = '{account}'; \
             DELETE FROM accounts WHERE id = '{account}'"
        ))
        .await;
}

/// An `account_deleted` audit row naming `account`, as 07's purge writes it.
pub async fn audit_deleted(env: &Env, account: Uuid) {
    let event = AuditEvent {
        subject: Some(SubjectRef {
            subject_type: "account",
            id: account,
        }),
        ..AuditEvent::new(AuditEventKind::AccountDeleted)
    };
    env.audit().record(event).await.expect("audit row");
}

/// A finished account deletion: the rows gone and the audit row written.
pub async fn finalize_deletion(env: &Env, account: Uuid) {
    drop_account_rows(env, account).await;
    audit_deleted(env, account).await;
}
