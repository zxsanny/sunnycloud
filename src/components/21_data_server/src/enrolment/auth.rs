//! `DataServerAuthenticator` on the main server: only an enrolled data server's own token (or its pending rotated
//! token) is accepted, and only when the enrolment was made under the database epoch in force (AC-6: a restore of an
//! older database is followed by an epoch bump, so every enrolment from before it is refused and the data server
//! enrols again). Every refusal is the one `Forbidden`. The row is read on every call, so a revoke is refused from
//! its commit on.
//!
//! Rotation (contract `DataServerEnrolment::rotate`): with a rotation asked, or a minted token not used yet, a
//! contact with the current token mints a new token, keeps only its hash as pending and returns it once; the first
//! contact with the pending token makes it the token, and the old one stops.

use std::sync::Arc;

use contracts::{
    DataServerAuthError, DataServerAuthenticator, DataServerIdentity, EpochAdmin, async_trait,
};
use sc_clock::Clock;
use sc_db::Db;
use sc_ids::{RawToken, ct_eq, sha256_token};
use sc_observability::log_warn;

use super::repo::{self, Matched, Write};
use crate::{credential, fault};

pub struct MainAuthenticator {
    db: Db,
    clock: Arc<dyn Clock>,
    epoch: Arc<dyn EpochAdmin>,
}

impl MainAuthenticator {
    /// `epoch` gives the database epoch an enrolment must have been made under (05).
    pub fn new(db: Db, clock: Arc<dyn Clock>, epoch: Arc<dyn EpochAdmin>) -> Self {
        MainAuthenticator { db, clock, epoch }
    }
}

/// What the presented hash is to the matched row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Refuse,
    /// The current token, nothing to rotate.
    Accept,
    /// The current token with a rotation asked or a pending token unused: mint (again).
    AcceptAndMint,
    /// The pending token's first use.
    Promote,
}

/// Both stored hashes are compared in constant time; the enrolment must not be older than `db_epoch`.
fn decide(matched: &Matched, presented: &[u8], db_epoch: i64) -> Decision {
    let current = ct_eq(&matched.token_hash, presented);
    let pending = matched
        .pending_token_hash
        .as_deref()
        .is_some_and(|pending| ct_eq(pending, presented));
    let in_epoch = matched
        .epoch_at_enrol
        .is_some_and(|enrolled| enrolled >= db_epoch);
    match (in_epoch, current, pending) {
        (false, _, _) | (true, false, false) => Decision::Refuse,
        (true, _, true) => Decision::Promote,
        (true, true, false)
            if matched.rotation_requested || matched.pending_token_hash.is_some() =>
        {
            Decision::AcceptAndMint
        }
        (true, true, false) => Decision::Accept,
    }
}

#[async_trait]
impl DataServerAuthenticator for MainAuthenticator {
    /// `bearer` is the token after `Bearer `; a missing header arrives as an empty string.
    async fn authenticate(&self, bearer: &str) -> Result<DataServerIdentity, DataServerAuthError> {
        let Some(presented) = credential::hash_of(bearer, credential::TOKEN_PREFIX) else {
            return Err(refused());
        };
        let db_epoch = self
            .epoch
            .marker_status()
            .await
            .map_err(|error| unexpected(fault::caused("database epoch not read", None, error)))?
            .db_epoch;
        // Made before the transaction, used only if a rotation mints: the transaction does no work but SQL.
        let candidate = credential::new_token()
            .map_err(|error| unexpected(fault::caused("token not made", None, error)))?;
        let presented = presented.as_bytes().to_vec();
        let decided = repo::authenticate(&self.db, &presented, self.clock.now_utc(), |matched| {
            answer(matched, &presented, db_epoch, candidate)
        })
        .await
        .map_err(|error| unexpected(fault::caused("data server not authenticated", None, error)))?;
        decided.ok_or_else(refused)
    }
}

/// The write and the identity of a decision; `None` refuses and writes nothing. A rotation hands out `candidate`
/// and stores only its hash.
fn answer(
    matched: &Matched,
    presented: &[u8],
    db_epoch: i64,
    candidate: RawToken,
) -> Option<(Write, DataServerIdentity)> {
    let identity = |rotated_token: Option<RawToken>| DataServerIdentity {
        id: matched.id,
        rotated_token,
    };
    match decide(matched, presented, db_epoch) {
        Decision::Refuse => None,
        Decision::Accept => Some((Write::Contact, identity(None))),
        Decision::Promote => Some((Write::Promote, identity(None))),
        Decision::AcceptAndMint => {
            let hash = sha256_token(candidate.expose()).into_bytes().to_vec();
            Some((Write::Mint(hash), identity(Some(candidate))))
        }
    }
}

fn refused() -> DataServerAuthError {
    log_warn!("data server authentication refused");
    DataServerAuthError::Forbidden
}

fn unexpected(fault: contracts::Fault) -> DataServerAuthError {
    DataServerAuthError::Unexpected(fault)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    const CURRENT: [u8; 32] = [1; 32];
    const PENDING: [u8; 32] = [2; 32];
    const OTHER: [u8; 32] = [3; 32];

    fn matched(pending: bool, rotation_requested: bool, epoch: Option<i64>) -> Matched {
        Matched {
            id: Uuid::nil(),
            token_hash: CURRENT.to_vec(),
            pending_token_hash: pending.then(|| PENDING.to_vec()),
            rotation_requested,
            epoch_at_enrol: epoch,
        }
    }

    #[test]
    fn the_decision_follows_the_token_the_rotation_and_the_epoch() {
        // Arrange
        let cases = [
            (matched(false, false, Some(5)), CURRENT, 5, Decision::Accept),
            (
                matched(false, true, Some(5)),
                CURRENT,
                5,
                Decision::AcceptAndMint,
            ),
            (
                matched(true, false, Some(5)),
                CURRENT,
                5,
                Decision::AcceptAndMint,
            ),
            (matched(true, false, Some(5)), PENDING, 5, Decision::Promote),
            (matched(true, true, Some(5)), OTHER, 5, Decision::Refuse),
            (matched(false, false, Some(4)), CURRENT, 5, Decision::Refuse),
            (matched(true, false, Some(4)), PENDING, 5, Decision::Refuse),
            (matched(false, false, None), CURRENT, 0, Decision::Refuse),
            (matched(false, false, Some(6)), CURRENT, 5, Decision::Accept),
        ];

        for (row, presented, db_epoch, expected) in cases {
            // Act
            let decision = decide(&row, &presented, db_epoch);

            // Assert
            assert_eq!(decision, expected, "{presented:?} at epoch {db_epoch}");
        }
    }
}
