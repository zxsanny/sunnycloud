//! [`MainLink`]: this data server's end of the data server routes (AZ-4516) over HTTPS to the main server's web
//! address (or the address setting's private path, D8). It joins with a join code (D9), fetches and confirms the
//! sealed key bundle (D11), implements the copy engine's [`CopyLink`] towards the main server, reports this data
//! server's status (AZ-4520), and keeps what its answers show: the last contact and the main server's clock
//! ([`MainClockSkew`]). Plain HTTP is taken for a loopback host only.

pub(crate) mod call;
mod wire;

pub(crate) use wire::piece;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::{
    ByteRange, ByteStream, Confirmed, CopyStatusItem, DataServerRunError, Holder, PieceOutcome,
    RepairPage, SealedBundle, StreamError, WantedPage, async_trait,
};
use futures_util::StreamExt;
use reqwest::{Client, Method, Response, StatusCode, Url};
use sc_clock::{Clock, Timestamp};
use serde_json::Value;
use uuid::Uuid;

use self::call::{Payload, refused, transport};
use crate::copy::{CopyLink, LinkError};
use crate::credentials::DataServerCredentials;
use crate::fault;
use crate::https::{self, AddressError, Limits};
use crate::removal::MainClockSkew;

const ENROLMENTS: &str = "/api/v1/data-server-enrolments";
const BUNDLE: &str = "/api/v1/data-server/key-bundles/current";
const READINESS: &str = "/api/v1/data-server/readiness";
const WANTED: &str = "/api/v1/data-server/wanted-blobs";
const NEEDS: &str = "/api/v1/data-server/repair-needs";
const STATUS_REPORT: &str = "/api/v1/data-server/status-report";
/// The largest JSON answer read (a page of 500 wanted files is far smaller).
const MAX_JSON: usize = 8 << 20;
const LIMITS: Limits = Limits {
    connect: Duration::from_secs(10),
    read: Duration::from_secs(60),
    total: None,
};

/// What the main server says of this data server for the completeness check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainReadiness {
    /// The release the main server runs.
    pub release: String,
    /// Whether this data server confirmed the newest master key of the main server's ring (false also before its
    /// first confirmation).
    pub newest_key_held: bool,
}

pub struct MainLink {
    client: Client,
    base: Url,
    credentials: Arc<DataServerCredentials>,
    clock: Arc<dyn Clock>,
    contact: Mutex<Option<Timestamp>>,
    /// The main server's clock against this one, in microseconds, at the last answer with a `Date`.
    skew: Mutex<Option<u64>>,
}

impl MainLink {
    /// `main_address` is the main server's web address or the address setting. Opens no socket.
    pub fn new(
        main_address: &str,
        credentials: Arc<DataServerCredentials>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, AddressError> {
        Ok(MainLink {
            base: https::checked(main_address)?,
            client: https::client(LIMITS)?,
            credentials,
            clock,
            contact: Mutex::new(None),
            skew: Mutex::new(None),
        })
    }

    /// When the main server last answered, on this machine's clock.
    pub fn last_contact(&self) -> Option<Timestamp> {
        *self.contact.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The join of D9: a fresh key pair, the code exchanged for this data server's id and token, both kept.
    pub async fn join(&self, join_code: &str) -> Result<Uuid, DataServerRunError> {
        let public_key = self.credentials.make_key_pair().await?;
        let url = self.base.join(ENROLMENTS).map_err(|_| {
            DataServerRunError::Unexpected(fault::event("main server path not joined", None))
        })?;
        let answer = self
            .client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(wire::join_request(join_code, &public_key.0).to_string())
            .send()
            .await
            .map_err(|error| run_error(transport(error)))?;
        self.saw_contact();
        let enrolled = match answer.status() {
            status if status.is_success() => read_json(answer)
                .await
                .and_then(|value| wire::enrolled(&value).ok_or_else(malformed))
                .map_err(run_error)?,
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED | StatusCode::BAD_REQUEST => {
                return Err(DataServerRunError::JoinRefused);
            }
            status => return Err(run_error(refused(status))),
        };
        self.credentials.keep_enrolment(&enrolled).await?;
        Ok(enrolled.id)
    }

    /// This data server's sealed bundle, current version. Each call seals a new version with a new replication
    /// password on the main server: only the key refresh calls it.
    pub async fn key_bundle(&self) -> Result<SealedBundle, LinkError> {
        let answer = self.call(Method::GET, BUNDLE, None, Payload::Empty).await?;
        wire::bundle(&read_json(answer).await?).ok_or_else(malformed)
    }

    /// The main server's view of this data server for the completeness check (AZ-4517); reads only.
    pub async fn readiness(&self) -> Result<MainReadiness, LinkError> {
        let answer = self
            .call(Method::GET, READINESS, None, Payload::Empty)
            .await?;
        wire::readiness(&read_json(answer).await?).ok_or_else(malformed)
    }

    /// Confirms bundle `version` holding `key_ids`; the answer says whether its replication password is live.
    pub async fn confirm(&self, version: i64, key_ids: &[i16]) -> Result<Confirmed, LinkError> {
        let path = format!("/api/v1/data-server/key-bundles/{version}/confirmation");
        let answer = self
            .call(
                Method::PUT,
                &path,
                None,
                Payload::Json(wire::confirm_request(key_ids)),
            )
            .await?;
        wire::confirmed(&read_json(answer).await?).ok_or_else(malformed)
    }

    /// Hands this data server's status to the main server (AZ-4520).
    pub async fn report_status(&self, item: &CopyStatusItem) -> Result<(), LinkError> {
        let answer = self
            .call(
                Method::PUT,
                STATUS_REPORT,
                None,
                Payload::Json(wire::status_report(item)),
            )
            .await?;
        success(answer.status())
    }

    fn saw_contact(&self) {
        self.contact
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(self.clock.now_utc());
    }

    async fn page(&self, path: &str, after: Option<Uuid>, limit: u32) -> Result<Value, LinkError> {
        let mut path = format!("{path}?limit={limit}");
        if let Some(after) = after {
            path.push_str(&format!("&after={after}"));
        }
        let answer = self.call(Method::GET, &path, None, Payload::Empty).await?;
        read_json(answer).await
    }
}

#[async_trait]
impl CopyLink for MainLink {
    async fn wanted(&self, after: Option<Uuid>, limit: u32) -> Result<WantedPage, LinkError> {
        wire::wanted(&self.page(WANTED, after, limit).await?).ok_or_else(malformed)
    }

    /// Only the main server is reachable from here (no data server serves another in the copy slice).
    async fn open_range(
        &self,
        holder: Holder,
        blob_id: Uuid,
        range: ByteRange,
    ) -> Result<ByteStream, LinkError> {
        if holder != Holder::Main {
            return Err(LinkError::UnknownHolder);
        }
        let path = format!("/api/v1/data-server/stored-blobs/{blob_id}");
        let header = format!("bytes={}-{}", range.start, range.end);
        let answer = self
            .call(Method::GET, &path, Some(header), Payload::Empty)
            .await?;
        if answer.status() != StatusCode::PARTIAL_CONTENT {
            return Err(match answer.status() {
                status if status.is_success() => malformed(),
                status => refused(status),
            });
        }
        Ok(bounded(answer, range.end - range.start + 1))
    }

    async fn repair_needs(&self, after: Option<Uuid>, limit: u32) -> Result<RepairPage, LinkError> {
        wire::repair_needs(&self.page(NEEDS, after, limit).await?).ok_or_else(malformed)
    }

    async fn offer_repair_piece(
        &self,
        blob_id: Uuid,
        stored_len: u64,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, LinkError> {
        let path = format!(
            "/api/v1/data-server/repair-offers/{blob_id}/pieces/{offset}?stored_len={stored_len}"
        );
        let body = reqwest::Body::wrap_stream(body);
        let answer = self
            .call(Method::PUT, &path, None, Payload::Stream(body))
            .await?;
        wire::piece(&read_json(answer).await?).ok_or_else(malformed)
    }
}

#[async_trait]
impl MainClockSkew for MainLink {
    async fn skew(&self) -> Option<Duration> {
        let skew = *self.skew.lock().unwrap_or_else(PoisonError::into_inner);
        skew.map(Duration::from_micros)
    }
}

/// The run loop's error for a link failure.
pub(crate) fn run_error(error: LinkError) -> DataServerRunError {
    match error {
        LinkError::Refused => DataServerRunError::Revoked,
        LinkError::Unreachable => DataServerRunError::MainUnreachable,
        LinkError::Unexpected(fault) => DataServerRunError::Unexpected(fault),
        _ => DataServerRunError::Unexpected(fault::event("main server refused the call", None)),
    }
}

pub(crate) fn malformed() -> LinkError {
    LinkError::Unexpected(fault::event("main server answer malformed", None))
}

pub(crate) fn success(status: StatusCode) -> Result<(), LinkError> {
    if status.is_success() {
        Ok(())
    } else {
        Err(refused(status))
    }
}

/// A JSON answer of at most [`MAX_JSON`] bytes; any other status is its error.
pub(crate) async fn read_json(mut answer: Response) -> Result<Value, LinkError> {
    success(answer.status())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(transport)? {
        if bytes.len() + chunk.len() > MAX_JSON {
            return Err(malformed());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| malformed())
}

/// The answer's body, failing once it passes `length` bytes (the range asked for).
pub(crate) fn bounded(answer: Response, length: u64) -> ByteStream {
    let mut left = length;
    Box::pin(answer.bytes_stream().map(move |chunk| {
        let chunk = chunk.map_err(|error| {
            StreamError::Source(fault::caused("range not read", None, error.without_url()))
        })?;
        let size = u64::try_from(chunk.len()).unwrap_or(u64::MAX);
        left = left.checked_sub(size).ok_or_else(|| {
            StreamError::Source(fault::event("range answer longer than asked", None))
        })?;
        Ok(chunk)
    }))
}
