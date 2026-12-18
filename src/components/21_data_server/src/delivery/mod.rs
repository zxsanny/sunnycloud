//! `KeyDelivery` on the main server (D11): the sealed key bundle of one data server (04 seals it, D19), its
//! confirmation, which makes the bundle's replication password the login's (D21), and the rotation gate with the
//! admin's override.
//!
//! Confirmations are applied one at a time (one API process, ADR-002): a confirmation reads the row, applies its
//! verifier to the login and records it before the next one reads, so an older version's verifier can never reach the
//! login after a newer one's. The statements also never lower the live or the confirmed version.

mod key_repo;

use std::sync::Arc;

use contracts::{
    Actor, Confirmed, EpochAdmin, KeyDelivery, KeyDeliveryError, KeyGate, KeyringTransfer,
    RECIPIENT_PUBLIC_KEY_LEN, ReplicationAccess, SealContext, SealedBundle, async_trait,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditWriter};
use sc_clock::Clock;
use sc_db::Db;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::admin;
use crate::db_certificates::DatabaseCertificates;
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
    epoch: Arc<dyn EpochAdmin>,
    db_certificates: DatabaseCertificates,
    /// Held from a confirmation's read to its record, across `set_verifier`.
    one_confirmation: Mutex<()>,
}

impl MainKeyDelivery {
    /// `transfer` is the main server's loaded keyring; `replication` re-passwords the data servers' replication
    /// logins (AZ-4518); `epoch` gives the database epoch an enrolment must have been made under to count at the
    /// rotation gate (05); `db_certificates` are the database's TLS certificates each bundle carries (AZ-4518, D25).
    pub fn new(
        db: Db,
        audit: AuditWriter,
        clock: Arc<dyn Clock>,
        transfer: Arc<dyn KeyringTransfer>,
        replication: Arc<dyn ReplicationAccess>,
        epoch: Arc<dyn EpochAdmin>,
        db_certificates: DatabaseCertificates,
    ) -> Self {
        MainKeyDelivery {
            db,
            audit,
            clock,
            transfer,
            replication,
            epoch,
            db_certificates,
            one_confirmation: Mutex::new(()),
        }
    }

    /// The enrolled data servers that would lose replication if the database stopped using `certificate` (PEM, as in
    /// the certificate folder): those whose last confirmed bundle does not carry it, counted as at the key gate. A
    /// renewal retires the old certificate only once this is empty for the new one (AZ-4518, D25).
    pub async fn lacking_certificate(
        &self,
        certificate: &[u8],
    ) -> Result<Vec<Uuid>, KeyDeliveryError> {
        let db_epoch = self.db_epoch().await?;
        key_repo::lacking_certificate(&self.db, &Sha256::digest(certificate), db_epoch)
            .await
            .map_err(|error| unexpected(fault::caused("certificate gate not read", None, error)))
    }

    /// The database epoch an enrolment counts under at the gate (05).
    async fn db_epoch(&self) -> Result<i64, KeyDeliveryError> {
        self.epoch
            .marker_status()
            .await
            .map(|status| status.db_epoch)
            .map_err(|error| unexpected(fault::caused("database epoch not read", None, error)))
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
        let next = key_repo::next_bundle(&self.db, data_server_id)
            .await
            .map_err(|error| unexpected(fault::caused("bundle version not raised", id, error)))?
            .ok_or(KeyDeliveryError::NotFound)?;
        let (version, public_key) = (next.version, next.public_key);
        let login = next
            .login
            .ok_or_else(|| unexpected(fault::event("enrolled row has no replication login", id)))?;
        let recipient: [u8; RECIPIENT_PUBLIC_KEY_LEN] = public_key
            .as_slice()
            .try_into()
            .map_err(|_| unexpected(fault::event("stored public key has the wrong length", id)))?;
        let password = scram::new_password()
            .map_err(|failure| unexpected(fault::event(failure.what(), id)))?;
        let verifier = scram::new_verifier(&password)
            .map_err(|failure| unexpected(fault::event(failure.what(), id)))?;
        let db_certificates = self.db_certificates.read().await.map_err(|error| {
            unexpected(fault::caused("database certificates not read", id, error))
        })?;
        let cert_digests: Vec<Vec<u8>> = db_certificates
            .iter()
            .map(|certificate| Sha256::digest(certificate).to_vec())
            .collect();
        // No row: revoked since the raise, or a newer bundle already waits (the caller fetches again).
        let staged =
            key_repo::stage_password(&self.db, data_server_id, version, &verifier, &cert_digests)
                .await
                .map_err(|error| {
                    unexpected(fault::caused("replication password not staged", id, error))
                })?;
        if !staged {
            return Err(KeyDeliveryError::NotFound);
        }
        let extra = BundleExtra {
            replication_password: password,
            replication_login: Some(login),
            db_certificates,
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

    /// Reads the row (short), applies the pending verifier when `version` is the pending one and not below the live
    /// one (outside any transaction), then records the loaded ids, the version, the contact and, when applied, the
    /// live version in one statement (D20, D21). One confirmation at a time; a version below the confirmed or the
    /// live one never lowers them.
    async fn confirm(
        &self,
        data_server_id: Uuid,
        version: i64,
        key_ids: &[i16],
    ) -> Result<Confirmed, KeyDeliveryError> {
        let id = Some(data_server_id);
        let _one = self.one_confirmation.lock().await;
        let state = key_repo::password_state(&self.db, data_server_id)
            .await
            .map_err(|error| unexpected(fault::caused("password state not read", id, error)))?
            .ok_or(KeyDeliveryError::NotFound)?;
        if version < 1 || state.bundle_version.is_none_or(|sealed| version > sealed) {
            return Err(KeyDeliveryError::NotFound);
        }
        let pending = state.pending.filter(|(pending_version, _)| {
            *pending_version == version && state.live_version.is_none_or(|live| live < version)
        });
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
        let db_epoch = self.db_epoch().await?;
        let (missing, overridden) = key_repo::gate(&self.db, key_id, db_epoch)
            .await
            .map_err(|error| unexpected(fault::caused("key gate not read", None, error)))?;
        Ok(KeyGate {
            key_id,
            missing,
            overridden,
        })
    }

    /// The newest id of the ring 04 has loaded; the main server loads it before it serves anything.
    async fn newest_gate(&self) -> Result<KeyGate, KeyDeliveryError> {
        let newest = self
            .transfer
            .loaded_ring()
            .and_then(|ring| ring.key_ids.into_iter().max())
            .ok_or_else(|| unexpected(fault::event("main key ring not loaded", None)))?;
        self.gate(newest).await
    }

    async fn override_gate(&self, actor: &Actor, key_id: i16) -> Result<KeyGate, KeyDeliveryError> {
        if !admin::may_administer(actor) {
            return Err(KeyDeliveryError::Forbidden);
        }
        check_key_id(key_id)?;
        let db_epoch = self.db_epoch().await?;
        let (account, session) = admin::audit_actor(actor);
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
            (key_id, db_epoch),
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
