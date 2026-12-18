//! The data server's receiver of its sealed key bundle (D11, D19 to D21): refuses a version older than the one it
//! holds, hands the bundle to 04's `KeyringTransfer::install_sealed_ring` with this server's secret, id and the clear
//! version (04 opens it, anchors it with this server's own key check file, installs the new keys and reloads the
//! running ring), parses 21's extra bytes, then keeps the version, the replication password as pending and the
//! certificates in its state folder, `<state root>/<data server id>`: a new enrolment (a new id, whose
//! bundles start again at version 1) starts with an empty folder, and an earlier id's folder is left as it was. The
//! main server's answer to the confirmation decides whether the pending password becomes the live one. The run loop's `refresh_keys` (AZ-4521) calls [`KeyBundleReceiver::receive`],
//! confirms over the link, then calls [`KeyBundleReceiver::confirmed`]; at start it re-confirms
//! [`KeyBundleReceiver::pending_version`] first.

mod state;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use contracts::{
    Confirmed, DataServerRunError, KeyTransferError, KeyringTransfer, RecipientSecret, SealContext,
    SealedBundle, SealedRing,
};
use sc_observability::{log_info, log_warn};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::extra::BundleExtra;
use crate::fault;
use state::Received;

/// What the confirmation of an installed bundle carries: its version and the key ids the running keyring has
/// loaded (D20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedBundle {
    pub version: i64,
    pub key_ids: Vec<i16>,
}

pub struct KeyBundleReceiver {
    data_server_id: Uuid,
    secret: RecipientSecret,
    transfer: Arc<dyn KeyringTransfer>,
    state_folder: PathBuf,
    one_at_a_time: Mutex<()>,
}

/// The bundle version and the missing secrets of [`KeyBundleReceiver::held`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub version: Option<i64>,
    pub missing_secrets: Vec<&'static str>,
}

impl KeyBundleReceiver {
    /// `transfer` is this data server's running keyring with its key folder; `state_root` holds one folder per
    /// enrolment, `<state_root>/<data_server_id>`, with the bundle version, the replication passwords and the
    /// certificates, readable by this server's own account only.
    pub fn new(
        data_server_id: Uuid,
        secret: RecipientSecret,
        transfer: Arc<dyn KeyringTransfer>,
        state_root: &Path,
    ) -> Self {
        KeyBundleReceiver {
            data_server_id,
            secret,
            transfer,
            state_folder: state_root.join(data_server_id.to_string()),
            one_at_a_time: Mutex::new(()),
        }
    }

    /// This enrolment's state folder: the standby reads `replication_password`, `replication_login`,
    /// `replication_slot` and `db_certificates.pem` (its `sslrootcert`) there (AZ-4518, D26).
    pub fn state_folder(&self) -> &Path {
        &self.state_folder
    }

    /// Installs a bundle and keeps its password as pending; returns the version and the loaded key ids for the
    /// confirmation. A bundle older than the one held, one that does not open for this server and its clear version,
    /// a ring the key check file does not anchor and malformed extra bytes are `BundleRejected`, and the state folder
    /// does not change. Extra bytes are checked after 04's install, so with malformed ones the keys 04 verified and
    /// installed stay (genuine and anchored); the version is not stored, so the next bundle is taken again.
    pub async fn receive(
        &self,
        bundle: &SealedBundle,
    ) -> Result<ReceivedBundle, DataServerRunError> {
        let _one = self.one_at_a_time.lock().await;
        let id = Some(self.data_server_id);
        let held = self
            .in_folder(state::read_version)
            .await?
            .map_err(|error| {
                DataServerRunError::Unexpected(fault::caused("bundle version not read", id, error))
            })?;
        if held.is_some_and(|held| bundle.version < held) {
            return Err(rejected(Refusal::Older));
        }
        let context = SealContext {
            data_server_id: self.data_server_id,
            version: bundle.version,
        };
        // 04's `SealedRing` is the bundle itself (D19); the copy is sealed bytes only.
        let sealed = SealedRing(bundle.sealed.clone());
        let installed = self
            .transfer
            .install_sealed_ring(&sealed, &self.secret, &context)
            .await
            .map_err(|error| match error {
                KeyTransferError::Rejected | KeyTransferError::KeyCheckMismatch => {
                    rejected(Refusal::RingRefused)
                }
                KeyTransferError::Unexpected(cause) => DataServerRunError::Unexpected(cause),
            })?;
        let extra = BundleExtra::decode(&installed.extra)
            .ok_or_else(|| rejected(Refusal::ExtraMalformed))?;
        let received = Received {
            version: bundle.version,
            replication_password: extra.replication_password,
            replication_login: extra.replication_login,
            db_certificates: extra.db_certificates,
        };
        self.in_folder(move |folder| state::write_received(folder, &received))
            .await?
            .map_err(|error| {
                DataServerRunError::Unexpected(fault::caused("key state not written", id, error))
            })?;
        log_info!("key bundle installed");
        Ok(ReceivedBundle {
            version: bundle.version,
            key_ids: installed.keyring.key_ids,
        })
    }

    /// Applies the main server's answer to the confirmation of `version`: on `password_live` the pending password of
    /// `version` becomes the live one. Returns whether it did; "not live", or no pending password of `version`,
    /// changes nothing and the live password stays.
    pub async fn confirmed(
        &self,
        version: i64,
        answer: Confirmed,
    ) -> Result<bool, DataServerRunError> {
        if !answer.password_live {
            return Ok(false);
        }
        let _one = self.one_at_a_time.lock().await;
        self.in_folder(move |folder| state::promote(folder, version))
            .await?
            .map_err(|error| {
                DataServerRunError::Unexpected(fault::caused(
                    "replication password not switched",
                    Some(self.data_server_id),
                    error,
                ))
            })
    }

    /// The version whose password still waits for "live", left by an earlier run (a lost reply or a cut); the start
    /// confirms it again with the running keyring's ids before anything else (AZ-4521).
    pub async fn pending_version(&self) -> Result<Option<i64>, DataServerRunError> {
        let _one = self.one_at_a_time.lock().await;
        self.in_folder(state::read_pending_version)
            .await?
            .map_err(|error| {
                DataServerRunError::Unexpected(fault::caused(
                    "pending password version not read",
                    Some(self.data_server_id),
                    error,
                ))
            })
    }

    /// What the state folder holds for the completeness check: the bundle version and the secrets it lacks.
    pub async fn held(&self) -> Result<Held, DataServerRunError> {
        let _one = self.one_at_a_time.lock().await;
        self.in_folder(|folder| {
            Ok::<_, std::io::Error>(Held {
                version: state::read_version(folder)?,
                missing_secrets: state::missing_secrets(folder)?,
            })
        })
        .await?
        .map_err(|error| {
            DataServerRunError::Unexpected(fault::caused(
                "key state not read",
                Some(self.data_server_id),
                error,
            ))
        })
    }

    /// Runs `work` on the state folder on the blocking pool.
    async fn in_folder<T, F>(&self, work: F) -> Result<T, DataServerRunError>
    where
        F: FnOnce(&std::path::Path) -> T + Send + 'static,
        T: Send + 'static,
    {
        let folder = self.state_folder.clone();
        tokio::task::spawn_blocking(move || work(&folder))
            .await
            .map_err(|error| {
                DataServerRunError::Unexpected(fault::caused(
                    "key state task failed",
                    Some(self.data_server_id),
                    error,
                ))
            })
    }
}

/// Why a bundle was refused: the log line says it, the error is the one answer the run loop and the status see.
#[derive(Clone, Copy)]
enum Refusal {
    Older,
    RingRefused,
    ExtraMalformed,
}

fn rejected(refusal: Refusal) -> DataServerRunError {
    match refusal {
        Refusal::Older => log_warn!("key bundle rejected: older than the one held"),
        Refusal::RingRefused => {
            log_warn!("key bundle rejected: does not open, or ring not anchored or malformed")
        }
        Refusal::ExtraMalformed => log_warn!("key bundle rejected: extra bytes malformed"),
    }
    DataServerRunError::BundleRejected
}
