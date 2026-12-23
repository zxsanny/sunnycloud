//! `StorageMachineAuthenticator`: a lent computer's own token, read from the row on every call, so a removal and a
//! disabled owner count from their commit on. A refusal never tells a computer to erase anything: after a restore of
//! an older database, or while its owner is disabled, its copies are still good.

use std::sync::Arc;

use contracts::{
    EpochAdmin, StorageMachineAuthError, StorageMachineAuthenticator, StorageMachineIdentity,
    async_trait,
};
use sc_clock::Clock;
use sc_db::Db;
use sc_ids::{TokenKind, ct_eq};
use sc_observability::log_warn;

use super::repo::{self, Known};
use crate::{credential, fault};

pub struct MainMachineAuthenticator {
    db: Db,
    clock: Arc<dyn Clock>,
    epoch: Arc<dyn EpochAdmin>,
}

impl MainMachineAuthenticator {
    pub fn new(db: Db, clock: Arc<dyn Clock>, epoch: Arc<dyn EpochAdmin>) -> Self {
        MainMachineAuthenticator { db, clock, epoch }
    }
}

/// Whom the row lets in: `None` refuses. A removed computer passes whatever its owner and epoch are, because all it
/// gets is the order to erase everything.
fn standing(known: &Known, db_epoch: i64) -> Option<StorageMachineIdentity> {
    let in_force = known.owner_active && known.epoch_at_join >= db_epoch;
    (known.removed || in_force).then_some(StorageMachineIdentity {
        id: known.id,
        removed: known.removed,
    })
}

#[async_trait]
impl StorageMachineAuthenticator for MainMachineAuthenticator {
    /// `bearer` is the token after `Bearer `; a missing header arrives as an empty string.
    async fn authenticate(
        &self,
        bearer: &str,
    ) -> Result<StorageMachineIdentity, StorageMachineAuthError> {
        let prefix = TokenKind::StorageMachineToken.prefix();
        let Some(presented) = credential::hash_of(bearer, prefix) else {
            return Err(refused());
        };
        let db_epoch = self
            .epoch
            .marker_status()
            .await
            .map_err(|error| failed("database epoch not read", error))?
            .db_epoch;
        let at = self.clock.now_utc();
        let known = repo::by_token(&self.db, presented.as_bytes(), at)
            .await
            .map_err(|error| failed("storage machine not authenticated", error))?
            .filter(|known| ct_eq(&known.token_hash, presented.as_bytes()));
        let Some(known) = known else {
            return Err(refused());
        };
        let identity = standing(&known, db_epoch).ok_or_else(refused)?;
        if known.contact_stale {
            repo::contact(&self.db, known.id, at)
                .await
                .map_err(|error| failed("contact not recorded", error))?;
        }
        Ok(identity)
    }
}

fn refused() -> StorageMachineAuthError {
    log_warn!("storage machine authentication refused");
    StorageMachineAuthError::Forbidden
}

fn failed<E>(what: &'static str, error: E) -> StorageMachineAuthError
where
    E: std::error::Error + Send + Sync + 'static,
{
    StorageMachineAuthError::Unexpected(fault::caused(what, None, error))
}
