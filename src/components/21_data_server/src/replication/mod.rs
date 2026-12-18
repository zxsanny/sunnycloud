//! The main server's `ReplicationAccess` (AZ-4518, D16, D24): one replication login and one physical slot per data
//! server, made and removed only by the SECURITY DEFINER functions of `sunnycloud_replication_admin`
//! (`deploy/postgres/initdb.d/20-replication-admin.sql`). The API role executes them and holds no role attribute of
//! its own (`sc_db`'s start check refuses one). The functions build the names from the id and refuse to make or
//! re-password a login while the history cap is unbounded. Statements: `repo.rs`.
//!
//! [`MainReplication::sweep`] removes every login and slot of this database whose data server is neither enrolled nor
//! waiting for its join: at the API's start (AZ-4521) and after each removal, so a removal that failed during a revoke
//! is finished later. A data server that is waiting for its join is kept, so a join whose login was just made is never
//! swept before its row turns enrolled.

mod repo;

use contracts::{
    ReplicationAccess, ReplicationAccessError, ReplicationLogin, ScramVerifier, async_trait,
};
use sc_db::{Db, RunError};
use sc_observability::log_warn;
use uuid::Uuid;

use crate::fault;
use repo::Refusal;

pub struct MainReplication {
    db: Db,
}

impl MainReplication {
    /// `db` is the API's pool (the `sunnycloud` role).
    pub fn new(db: Db) -> Self {
        MainReplication { db }
    }

    /// Removes the logins and slots of data servers that are neither enrolled nor waiting for their join, and returns
    /// how many it removed.
    pub async fn sweep(&self) -> Result<u32, ReplicationAccessError> {
        let removed = repo::sweep(&self.db)
            .await
            .map_err(|error| answer(error, "replication logins not swept", None))?;
        u32::try_from(removed).map_err(|_| {
            ReplicationAccessError::Unexpected(fault::event(
                "replication sweep counted a negative number",
                None,
            ))
        })
    }
}

#[async_trait]
impl ReplicationAccess for MainReplication {
    async fn create(
        &self,
        data_server_id: Uuid,
    ) -> Result<ReplicationLogin, ReplicationAccessError> {
        let (login_name, slot_name) =
            repo::create(&self.db, data_server_id)
                .await
                .map_err(|error| {
                    answer(error, "replication login not created", Some(data_server_id))
                })?;
        Ok(ReplicationLogin {
            login_name,
            slot_name,
        })
    }

    async fn set_verifier(
        &self,
        data_server_id: Uuid,
        verifier: &ScramVerifier,
    ) -> Result<(), ReplicationAccessError> {
        repo::set_verifier(&self.db, data_server_id, verifier.0.as_str())
            .await
            .map_err(|error| answer(error, "replication password not set", Some(data_server_id)))
    }

    /// Removes this data server's login and slot, then sweeps what an earlier failed removal left. The sweep is best
    /// effort: its failure is logged and the next one (at the API's start) finishes it, so a removal that worked is
    /// never reported as failed.
    async fn remove(&self, data_server_id: Uuid) -> Result<(), ReplicationAccessError> {
        repo::remove(&self.db, data_server_id)
            .await
            .map_err(|error| {
                answer(error, "replication login not removed", Some(data_server_id))
            })?;
        if let Err(error) = self.sweep().await {
            log_warn!("replication sweep after a removal failed", err = &error);
        }
        Ok(())
    }
}

fn answer(
    error: RunError<Refusal>,
    what: &'static str,
    data_server_id: Option<Uuid>,
) -> ReplicationAccessError {
    match error {
        RunError::Closure(Refusal::CapNotSet) => ReplicationAccessError::HistoryCapNotSet,
        RunError::Closure(Refusal::LoginAbsent) => ReplicationAccessError::LoginAbsent,
        RunError::Closure(Refusal::Db(error)) | RunError::Db(error) => {
            ReplicationAccessError::Unexpected(fault::caused(what, data_server_id, error))
        }
    }
}
