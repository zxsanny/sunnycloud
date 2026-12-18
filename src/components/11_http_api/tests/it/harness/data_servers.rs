//! Stubs of the data server ports (AZ-4516): the scripted data server authenticator, and recording stubs of the
//! enrolment, key delivery, copy source, repair intake and status board ports. Each call is one line of the ordered log of the
//! [`Script`]; a piece body is drained and logged as its byte count. A call nothing scripted fails as `Unexpected`.

use std::future::poll_fn;
use std::sync::{Arc, Mutex, PoisonError};

use contracts::*;
use sc_ids::{RawToken, TokenKind};
use sunnycloud_http_api::DataServerServices;
use uuid::Uuid;

use super::script::{Script, unscripted};

pub const DATA_SERVER_ID: Uuid = Uuid::from_u128(0xD5);
pub const DATA_SERVER_TOKEN: &str = "sc_dsv_live-token";
/// A token whose data server asked for a rotation: authenticating with it mints [`ROTATED_TOKEN`].
pub const ROTATING_TOKEN: &str = "sc_dsv_rotating-token";
pub const ROTATED_TOKEN: &str = "sc_dsv_minted-by-the-rotation";
/// A token the authenticator fails on, as an unreachable database would.
pub const FAULT_TOKEN: &str = "sc_dsv_fault-token";

/// 21's `DataServerAuthenticator` for the tests: two live tokens, one that fails unexpectedly, and one `Forbidden`
/// for everything else (no token, a join code, a session or device token, a rotated-out or revoked token).
#[derive(Default)]
pub struct ScriptedDataServerAuth {
    presented: Mutex<Vec<String>>,
}

impl ScriptedDataServerAuth {
    /// Every bearer 21 was asked about, in order; a request with no bearer shows as an empty string.
    pub fn calls(&self) -> Vec<String> {
        self.presented
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[contracts::async_trait]
impl DataServerAuthenticator for ScriptedDataServerAuth {
    async fn authenticate(&self, bearer: &str) -> Result<DataServerIdentity, DataServerAuthError> {
        self.presented
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(bearer.to_owned());
        match bearer {
            DATA_SERVER_TOKEN => Ok(DataServerIdentity {
                id: DATA_SERVER_ID,
                rotated_token: None,
            }),
            ROTATING_TOKEN => Ok(DataServerIdentity {
                id: DATA_SERVER_ID,
                rotated_token: Some(RawToken::from_presented(
                    TokenKind::DataServerToken,
                    ROTATED_TOKEN.to_owned(),
                )),
            }),
            FAULT_TOKEN => Err(DataServerAuthError::Unexpected(Box::new(
                std::io::Error::other("database unreachable at /var/lib/sunnycloud"),
            ))),
            _ => Err(DataServerAuthError::Forbidden),
        }
    }
}

async fn drain(mut body: ByteStream) -> usize {
    let mut bytes = 0;
    while let Some(chunk) = poll_fn(|cx| body.as_mut().poll_next(cx)).await {
        bytes += chunk
            .expect("the request body reaches the port intact")
            .len();
    }
    bytes
}

/// Where the replication tunnel connects in these tests: nothing listens there unless a test starts a listener.
pub const DATABASE_ADDRESS: &str = "127.0.0.1:9";
pub const RELEASE: &str = "0.0.0-test";

/// The recording stubs of the four ports over `script`, with the authenticator `auth`.
pub fn data_server_services(
    script: &Script,
    auth: Arc<ScriptedDataServerAuth>,
) -> DataServerServices {
    DataServerServices {
        enrolment: Arc::new(Stub(script.clone())),
        authenticator: auth,
        key_delivery: Arc::new(Stub(script.clone())),
        copy_source: Arc::new(Stub(script.clone())),
        repair_intake: Arc::new(Stub(script.clone())),
        status_board: Arc::new(Stub(script.clone())),
        database_address: DATABASE_ADDRESS.to_owned(),
        release: RELEASE.to_owned(),
    }
}

struct Stub(Script);

impl Stub {
    fn next<T: 'static, E: 'static>(
        &self,
        key: &'static str,
        unexpected: impl FnOnce(Fault) -> E,
    ) -> Result<T, E> {
        self.0
            .take::<Result<T, E>>(key)
            .unwrap_or_else(|| Err(unexpected(unscripted(key))))
    }
}

#[contracts::async_trait]
impl DataServerEnrolment for Stub {
    async fn add(&self, actor: &Actor, name: &str) -> Result<AddedDataServer, EnrolmentError> {
        self.0
            .record(format!("DataServerEnrolment::add ({actor:?}, {name:?})"));
        self.next("DataServerEnrolment::add", EnrolmentError::Unexpected)
    }

    async fn join(
        &self,
        join_code: &str,
        public_key: DataServerPublicKey,
    ) -> Result<Enrolled, EnrolmentError> {
        self.0.record(format!(
            "DataServerEnrolment::join ({join_code:?}, {} key bytes)",
            public_key.0.len()
        ));
        self.next("DataServerEnrolment::join", EnrolmentError::Unexpected)
    }

    fn note_refused_join(&self) {
        self.0
            .record("DataServerEnrolment::note_refused_join".to_owned());
    }

    async fn list(&self, actor: &Actor) -> Result<Vec<DataServerView>, EnrolmentError> {
        self.0
            .record(format!("DataServerEnrolment::list ({actor:?})"));
        self.next("DataServerEnrolment::list", EnrolmentError::Unexpected)
    }

    async fn rotate(&self, actor: &Actor, data_server_id: Uuid) -> Result<(), EnrolmentError> {
        self.0.record(format!(
            "DataServerEnrolment::rotate ({actor:?}, {data_server_id})"
        ));
        self.next("DataServerEnrolment::rotate", EnrolmentError::Unexpected)
    }

    async fn revoke(&self, actor: &Actor, data_server_id: Uuid) -> Result<(), EnrolmentError> {
        self.0.record(format!(
            "DataServerEnrolment::revoke ({actor:?}, {data_server_id})"
        ));
        self.next("DataServerEnrolment::revoke", EnrolmentError::Unexpected)
    }
}

#[contracts::async_trait]
impl KeyDelivery for Stub {
    async fn sealed_bundle(&self, data_server_id: Uuid) -> Result<SealedBundle, KeyDeliveryError> {
        self.0
            .record(format!("KeyDelivery::sealed_bundle ({data_server_id})"));
        self.next("KeyDelivery::sealed_bundle", KeyDeliveryError::Unexpected)
    }

    async fn confirm(
        &self,
        data_server_id: Uuid,
        version: i64,
        key_ids: &[i16],
    ) -> Result<Confirmed, KeyDeliveryError> {
        self.0.record(format!(
            "KeyDelivery::confirm ({data_server_id}, {version}, {key_ids:?})"
        ));
        self.next("KeyDelivery::confirm", KeyDeliveryError::Unexpected)
    }

    async fn gate(&self, key_id: i16) -> Result<KeyGate, KeyDeliveryError> {
        self.0.record(format!("KeyDelivery::gate ({key_id})"));
        self.next("KeyDelivery::gate", KeyDeliveryError::Unexpected)
    }

    async fn newest_gate(&self) -> Result<KeyGate, KeyDeliveryError> {
        self.0.record("KeyDelivery::newest_gate".to_owned());
        self.next("KeyDelivery::newest_gate", KeyDeliveryError::Unexpected)
    }

    async fn override_gate(&self, actor: &Actor, key_id: i16) -> Result<KeyGate, KeyDeliveryError> {
        self.0
            .record(format!("KeyDelivery::override_gate ({actor:?}, {key_id})"));
        self.next("KeyDelivery::override_gate", KeyDeliveryError::Unexpected)
    }
}

#[contracts::async_trait]
impl CopySource for Stub {
    async fn wanted(
        &self,
        data_server_id: Uuid,
        after: Option<Uuid>,
        limit: u32,
    ) -> Result<WantedPage, CopySourceError> {
        self.0.record(format!(
            "CopySource::wanted ({data_server_id}, {after:?}, {limit})"
        ));
        self.next("CopySource::wanted", CopySourceError::Unexpected)
    }

    async fn open_stored(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        range: Option<ByteRange>,
    ) -> Result<ByteStream, CopySourceError> {
        self.0.record(format!(
            "CopySource::open_stored ({data_server_id}, {blob_id}, {range:?})"
        ));
        self.next("CopySource::open_stored", CopySourceError::Unexpected)
    }

    async fn needs_repair(
        &self,
        data_server_id: Uuid,
        after: Option<Uuid>,
        limit: u32,
    ) -> Result<RepairPage, CopySourceError> {
        self.0.record(format!(
            "CopySource::needs_repair ({data_server_id}, {after:?}, {limit})"
        ));
        self.next("CopySource::needs_repair", CopySourceError::Unexpected)
    }
}

#[contracts::async_trait]
impl RepairIntake for Stub {
    async fn offer_piece(
        &self,
        data_server_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, RepairIntakeError> {
        let bytes = drain(body).await;
        self.0.record(format!(
            "RepairIntake::offer_piece ({data_server_id}, {blob_id}, {stored_len}, {offset}, {bytes} bytes)"
        ));
        self.next("RepairIntake::offer_piece", RepairIntakeError::Unexpected)
    }
}

#[contracts::async_trait]
impl DataServerStatusBoard for Stub {
    async fn report(
        &self,
        data_server_id: Uuid,
        report: &CopyStatusItem,
    ) -> Result<(), StatusBoardError> {
        self.0.record(format!(
            "DataServerStatusBoard::report ({data_server_id}, {report:?})"
        ));
        self.next(
            "DataServerStatusBoard::report",
            StatusBoardError::Unexpected,
        )
    }

    async fn site(&self, actor: &Actor) -> Result<Vec<CopyStatusItem>, StatusBoardError> {
        self.0
            .record(format!("DataServerStatusBoard::site ({actor:?})"));
        self.next("DataServerStatusBoard::site", StatusBoardError::Unexpected)
    }
}
