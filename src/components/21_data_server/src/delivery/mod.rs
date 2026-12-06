//! `KeyDelivery` on the main server (D11): the sealed key bundle of one data server (04 seals it, D19), its
//! confirmation, which makes the bundle's replication password the login's (D21), and the rotation gate with the
//! admin's override.

mod key_repo;

use std::sync::Arc;

use contracts::{
    Actor, Confirmed, KeyDelivery, KeyDeliveryError, KeyGate, KeyringTransfer, PrincipalKind,
    RECIPIENT_PUBLIC_KEY_LEN, ReplicationAccess, Role, SealContext, SealedBundle, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter};
use sc_clock::Clock;
use sc_db::Db;
use uuid::Uuid;

use crate::extra::BundleExtra;
use crate::fault;
use crate::scram;

const OVERRIDE_ACTION: &str = "data_server_key_gate_override";

pub struct MainKeyDelivery {
    db: Db,
    audit: AuditWriter,
    clock: Arc<dyn Clock>,
    transfer: Arc<dyn KeyringTransfer>,
    replication: Arc<dyn ReplicationAccess>,
    db_cert_fingerprint: Option<Vec<u8>>,
}

impl MainKeyDelivery {
    /// `transfer` is the main server's loaded keyring; `replication` re-passwords the data servers' replication
    /// logins (AZ-4518); `db_cert_fingerprint` is the database certificate's fingerprint the data servers pin (`None`
    /// until AZ-4518 provides it).
    pub fn new(
        db: Db,
        audit: AuditWriter,
        clock: Arc<dyn Clock>,
        transfer: Arc<dyn KeyringTransfer>,
        replication: Arc<dyn ReplicationAccess>,
        db_cert_fingerprint: Option<Vec<u8>>,
    ) -> Self {
        MainKeyDelivery {
            db,
            audit,
            clock,
            transfer,
            replication,
            db_cert_fingerprint,
        }
    }
}

#[async_trait]
impl KeyDelivery for MainKeyDelivery {
    /// The version is raised first (one statement); then, outside any transaction, a fresh replication password, its
    /// verifier stored as pending for that version (one statement), and 04's seal bound to the id and the version
    /// (D19, D21). The login keeps its password until the confirmation. A failure after the raise leaves a gap in the
    /// versions and nothing else.
    async fn sealed_bundle(&self, data_server_id: Uuid) -> Result<SealedBundle, KeyDeliveryError> {
        let id = Some(data_server_id);
        let (version, public_key) = key_repo::next_bundle(&self.db, data_server_id)
            .await
            .map_err(|error| unexpected(fault::caused("bundle version not raised", id, error)))?
            .ok_or(KeyDeliveryError::NotFound)?;
        let recipient: [u8; RECIPIENT_PUBLIC_KEY_LEN] = public_key
            .as_slice()
            .try_into()
            .map_err(|_| unexpected(fault::event("stored public key has the wrong length", id)))?;
        let password = scram::new_password()
            .map_err(|failure| unexpected(fault::event(failure.what(), id)))?;
        let verifier = scram::new_verifier(&password)
            .map_err(|failure| unexpected(fault::event(failure.what(), id)))?;
        // No row: revoked since the raise, or a newer bundle already waits (the caller fetches again).
        let staged = key_repo::stage_password(&self.db, data_server_id, version, &verifier)
            .await
            .map_err(|error| {
                unexpected(fault::caused("replication password not staged", id, error))
            })?;
        if !staged {
            return Err(KeyDeliveryError::NotFound);
        }
        let extra = BundleExtra {
            replication_password: password,
            db_cert_fingerprint: self.db_cert_fingerprint.clone(),
            takeover_secrets: Vec::new(),
        }
        .encode()
        .map_err(|_| unexpected(fault::event("key bundle part too large", id)))?;
        let context = SealContext {
            data_server_id,
            version,
        };
        let ring = self
            .transfer
            .seal_ring(&recipient, &context, &extra)
            .await
            .map_err(|error| unexpected(fault::caused("key bundle not sealed", id, error)))?;
        Ok(SealedBundle {
            version,
            sealed: ring.0,
        })
    }

    /// Reads the row (short), applies the pending verifier when `version` is the pending one (outside any
    /// transaction), then records the loaded ids, the version, the contact and, when applied, the live version in one
    /// statement (D20, D21).
    async fn confirm(
        &self,
        data_server_id: Uuid,
        version: i64,
        key_ids: &[i16],
    ) -> Result<Confirmed, KeyDeliveryError> {
        let id = Some(data_server_id);
        let state = key_repo::password_state(&self.db, data_server_id)
            .await
            .map_err(|error| unexpected(fault::caused("password state not read", id, error)))?
            .ok_or(KeyDeliveryError::NotFound)?;
        if version < 1 || state.bundle_version.is_none_or(|sealed| version > sealed) {
            return Err(KeyDeliveryError::NotFound);
        }
        let pending = state
            .pending
            .filter(|(pending_version, _)| *pending_version == version);
        let applied = match pending {
            Some((_, verifier)) => {
                self.replication
                    .set_verifier(data_server_id, &verifier)
                    .await
                    .map_err(|error| {
                        unexpected(fault::caused("replication password not applied", id, error))
                    })?;
                true
            }
            None => false,
        };
        let mut held = key_ids.to_vec();
        held.sort_unstable();
        held.dedup();
        let confirmation = key_repo::Confirmation {
            version,
            key_ids: &held,
            at: self.clock.now_utc(),
            applied,
        };
        let matched = key_repo::confirm(&self.db, data_server_id, &confirmation)
            .await
            .map_err(|error| unexpected(fault::caused("confirmation not recorded", id, error)))?;
        if !matched {
            return Err(KeyDeliveryError::NotFound);
        }
        Ok(Confirmed {
            password_live: applied || state.live_version == Some(version),
        })
    }

    async fn gate(&self, key_id: i16) -> Result<KeyGate, KeyDeliveryError> {
        check_key_id(key_id)?;
        let (missing, overridden) = key_repo::gate(&self.db, key_id)
            .await
            .map_err(|error| unexpected(fault::caused("key gate not read", None, error)))?;
        Ok(KeyGate {
            key_id,
            missing,
            overridden,
        })
    }

    async fn override_gate(&self, actor: &Actor, key_id: i16) -> Result<KeyGate, KeyDeliveryError> {
        authorize(actor)?;
        check_key_id(key_id)?;
        let (account, session) = match actor {
            Actor::Admin(principal) => (
                Some(principal.account_id),
                Some(principal.session_or_device_id),
            ),
            Actor::Operator => (None, None),
        };
        let event = AuditEvent {
            actor_account_id: account,
            actor_session_id: session,
            detail: AuditDetail::new()
                .with_code("action", OVERRIDE_ACTION)
                .with_int("master_key_id", i64::from(key_id)),
            ..AuditEvent::new(AuditEventKind::AdminAction)
        };
        let missing = key_repo::override_gate(
            &self.db,
            &self.audit,
            key_id,
            account,
            self.clock.now_utc(),
            event,
        )
        .await
        .map_err(|error| unexpected(fault::caused("key gate override not stored", None, error)))?;
        Ok(KeyGate {
            key_id,
            missing,
            overridden: true,
        })
    }
}

/// The rule of 07's admin services: a signed-in admin passes only with a session principal of role admin (a device
/// token never does, whatever its account's role); the operator is the trusted command line.
fn authorize(actor: &Actor) -> Result<(), KeyDeliveryError> {
    let permitted = match actor {
        Actor::Operator => true,
        Actor::Admin(principal) => {
            principal.kind == PrincipalKind::Session && principal.role == Role::Admin
        }
    };
    if permitted {
        Ok(())
    } else {
        Err(KeyDeliveryError::Forbidden)
    }
}

/// Master key ids are positive (04 refuses any other id in a ring); any other id names no key.
fn check_key_id(key_id: i16) -> Result<(), KeyDeliveryError> {
    if key_id > 0 {
        Ok(())
    } else {
        Err(KeyDeliveryError::NotFound)
    }
}

fn unexpected(fault: contracts::Fault) -> KeyDeliveryError {
    KeyDeliveryError::Unexpected(fault)
}

#[cfg(test)]
mod tests {
    use contracts::Principal;

    use super::*;

    fn admin(kind: PrincipalKind, role: Role) -> Actor {
        Actor::Admin(Principal {
            account_id: Uuid::nil(),
            kind,
            session_or_device_id: Uuid::nil(),
            role,
            label: String::new(),
        })
    }

    #[test]
    fn only_an_admin_session_or_the_operator_may_override() {
        // Arrange
        let cases = [
            (admin(PrincipalKind::Session, Role::Admin), true),
            (admin(PrincipalKind::Session, Role::User), false),
            (admin(PrincipalKind::Device, Role::Admin), false),
            (admin(PrincipalKind::Device, Role::User), false),
            (Actor::Operator, true),
        ];

        for (actor, expected) in cases {
            // Act
            let result = authorize(&actor);

            // Assert
            assert_eq!(result.is_ok(), expected, "{actor:?}");
            if !expected {
                assert!(matches!(result, Err(KeyDeliveryError::Forbidden)));
            }
        }
    }
}
