//! `ReplicationAccess` on the main server (D16): one replication login and one slot per data server, managed
//! through SECURITY DEFINER functions owned by `sunnycloud_replication_admin`. The API role calls these functions
//! and can neither `CREATE ROLE` nor `REPLICATION` itself (ADR-014). Statements: the migration
//! `create_dataserver_replication_admin` creates the functions; this module calls them.

use contracts::{
    ReplicationAccess, ReplicationAccessError, ReplicationLogin, ScramVerifier, async_trait,
};
use sc_db::{Db, DbError};
use uuid::Uuid;

use crate::fault;

const CREATE: &str = "SELECT login_name, slot_name FROM ds_repl_create($1)";
const SET_VERIFIER: &str = "SELECT ds_repl_set_verifier($1, $2)";
const REMOVE: &str = "SELECT ds_repl_remove($1)";
const SWEEP: &str = "SELECT ds_repl_sweep()";

pub struct MainReplication {
    db: Db,
}

impl MainReplication {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Remove every prefixed login and slot that has no enrolled row. Run at API start and after each revoke.
    pub async fn sweep(&self) -> Result<(), ReplicationAccessError> {
        self.db
            .run_system("ds_repl_sweep", async |tx| {
                sqlx::query(SWEEP).execute(tx.conn()).await?;
                Ok::<_, DbError>(())
            })
            .await
            .map_err(|e| unexpected(e, "replication sweep failed"))
    }
}

#[async_trait]
impl ReplicationAccess for MainReplication {
    async fn create(
        &self,
        data_server_id: Uuid,
    ) -> Result<ReplicationLogin, ReplicationAccessError> {
        self.db
            .run_system("ds_repl_create", async |tx| {
                let row: (String, String) = sqlx::query_as(CREATE)
                    .bind(data_server_id)
                    .fetch_one(tx.conn())
                    .await?;
                Ok::<_, DbError>(ReplicationLogin {
                    login_name: row.0,
                    slot_name: row.1,
                })
            })
            .await
            .map_err(|e| classify_or_unexpected(e, "replication login not created", data_server_id))
    }

    async fn set_verifier(
        &self,
        data_server_id: Uuid,
        verifier: &ScramVerifier,
    ) -> Result<(), ReplicationAccessError> {
        let verifier_text = verifier.0.clone();
        self.db
            .run_system("ds_repl_set_verifier", async |tx| {
                sqlx::query(SET_VERIFIER)
                    .bind(data_server_id)
                    .bind(&verifier_text)
                    .execute(tx.conn())
                    .await?;
                Ok::<_, DbError>(())
            })
            .await
            .map_err(|e| classify_or_unexpected(e, "replication verifier not set", data_server_id))
    }

    async fn remove(&self, data_server_id: Uuid) -> Result<(), ReplicationAccessError> {
        self.db
            .run_system("ds_repl_remove", async |tx| {
                sqlx::query(REMOVE)
                    .bind(data_server_id)
                    .execute(tx.conn())
                    .await?;
                Ok::<_, DbError>(())
            })
            .await
            .map_err(|e| unexpected(e, "replication login not removed"))
    }
}

fn classify_or_unexpected<E: std::error::Error + Send + Sync + 'static>(
    e: E,
    what: &'static str,
    id: Uuid,
) -> ReplicationAccessError {
    let msg = e.to_string();
    if msg.contains("max_slot_wal_keep_size is unbounded") {
        return ReplicationAccessError::HistoryCapNotSet;
    }
    if msg.contains("login absent:") {
        return ReplicationAccessError::LoginAbsent;
    }
    ReplicationAccessError::Unexpected(fault::caused(what, Some(id), e))
}

fn unexpected<E: std::error::Error + Send + Sync + 'static>(
    e: E,
    what: &'static str,
) -> ReplicationAccessError {
    ReplicationAccessError::Unexpected(fault::caused(what, None, e))
}
