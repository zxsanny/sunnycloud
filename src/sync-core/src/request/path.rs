use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use bytes::Bytes;
use sc_clock::{CancellationToken, Clock};
use sc_error::CorrelationId;
use sync_core_proto::RetryPolicy;
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::jitter::jitter;
use super::pace::Pace;
use super::transport::{Method, Transport, WireRequest, WireResponse};
use crate::download::LARGE_AT_ONCE;
use crate::error::{Mapped, SyncError};
use crate::host::{Credential, CredentialProvider, CredentialUnavailable};
use crate::wire_table::map_problem;

const API: &str = "/api/v1";

/// One request of an operation. `max_attempts` counts sends: 1 means no retry, so a 429 surfaces as
/// `RateLimited{retry_after}` and the caller decides.
#[derive(Clone, Debug)]
pub struct Request {
    pub method: Method,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
    pub max_attempts: u32,
}

/// A route's own reading of an error answer (status, raw body), consulted before the wire table: `Some`
/// replaces the table's value. For a refusal the table cannot tell apart because it is keyed by code only.
pub(crate) type Refusal = fn(u16, &[u8]) -> Option<SyncError>;

/// Whether a request carries the session credential and is answered to a 401 by a token rotation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Auth {
    Session,
    Anonymous,
}

/// The one way a request leaves the client. It reads the credential per request, ends with `Cancelled`
/// after [`cancel`](Self::cancel), stops all work after `account_not_active`, waits out `Retry-After`,
/// rotates a mobile session's tokens once on a 401 and repeats the request (`refresh.rs`), stops all work
/// when the session or device token is revoked, and turns every non-2xx answer into a value through the wire table.
/// A clone has the same sign-in, limits and end.
#[derive(Clone)]
pub struct RequestPath {
    transport: Arc<dyn Transport>,
    pub(super) credentials: Arc<dyn CredentialProvider>,
    pub(super) clock: Arc<dyn Clock>,
    policy: RetryPolicy,
    pub(super) pace: Arc<Pace>,
    pub(super) cancel: CancellationToken,
    account_stopped: Arc<AtomicBool>,
    /// Set when the session is revoked, the device token is refused or the rotated pair could not be stored.
    pub(super) auth_stopped: Arc<AtomicBool>,
    /// Written by the one rotation in flight (later 401s wait on it); read while a request takes its credential.
    pub(super) refresh_gate: Arc<tokio::sync::RwLock<()>>,
    /// Counts completed rotations: a 401 older than the current value is answered by the rotation that finished.
    pub(super) generation: Arc<AtomicU64>,
    /// Places for downloads of more than one block (`download.rs`).
    pub(crate) large_downloads: Arc<Semaphore>,
    /// The share whose files the requests are about; `None` for the account's own.
    share: Option<Uuid>,
}

impl RequestPath {
    pub fn new(
        transport: Arc<dyn Transport>,
        credentials: Arc<dyn CredentialProvider>,
        clock: Arc<dyn Clock>,
        policy: RetryPolicy,
    ) -> Self {
        Self {
            transport,
            credentials,
            clock,
            policy,
            pace: Arc::default(),
            cancel: CancellationToken::new(),
            account_stopped: Arc::default(),
            auth_stopped: Arc::default(),
            refresh_gate: Arc::default(),
            generation: Arc::default(),
            large_downloads: Arc::new(Semaphore::new(LARGE_AT_ONCE)),
            share: None,
        }
    }

    /// This path for the files of an item that somebody shares with the person: every request with the session goes to
    /// the same route under the share's prefix (`user_shares.md`, HTTP).
    #[must_use]
    pub fn within_share(&self, share: Uuid) -> Self {
        Self {
            share: Some(share),
            ..self.clone()
        }
    }

    fn target_of(&self, request: &Request, auth: Auth) -> String {
        match (self.share, request.target.strip_prefix(API)) {
            (Some(share), Some(route)) if auth == Auth::Session => {
                format!("{API}/received-shares/{share}{route}")
            }
            _ => request.target.clone(),
        }
    }

    /// Ends every request in flight and every sleep with `Cancelled`; nothing is sent afterwards.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Sends allowed to an operation without a reason of its own to differ: `sync.max_attempts_per_block`, at least 1.
    pub fn default_attempts(&self) -> u32 {
        self.policy.max_attempts_per_block.max(1)
    }

    /// Whether work may continue; executors call it between blocks, before building the next request.
    pub fn check(&self) -> Result<(), SyncError> {
        self.check_for(Auth::Session)
    }

    fn check_for(&self, auth: Auth) -> Result<(), SyncError> {
        if self.cancel.is_cancelled() {
            Err(SyncError::Cancelled)
        } else if self.account_stopped.load(Ordering::Acquire) {
            Err(SyncError::AccountNotActive)
        } else if auth == Auth::Session && self.auth_stopped.load(Ordering::Acquire) {
            Err(SyncError::Unauthorized)
        } else {
            Ok(())
        }
    }

    pub(super) fn stop_auth(&self) {
        self.auth_stopped.store(true, Ordering::Release);
    }

    /// A new sign-in ended the stop: the host holds fresh tokens now.
    pub(crate) fn resume_auth(&self) {
        self.auth_stopped.store(false, Ordering::Release);
    }

    /// Whether the host's credential is a desktop device token, which has no refresh token.
    pub(crate) async fn is_device_credential(&self) -> Result<bool, SyncError> {
        Ok(self.credential().await?.refresh.is_none())
    }

    /// The host's credential for one request. Unavailable is not a refusal: nothing is stopped or rotated.
    /// The host is asked on a blocking thread: a keyring that waits for the user must not hold up everything else.
    pub(super) async fn credential(&self) -> Result<Credential, SyncError> {
        let credentials = Arc::clone(&self.credentials);
        match tokio::task::spawn_blocking(move || credentials.bearer()).await {
            Ok(Ok(credential)) => Ok(credential),
            Ok(Err(CredentialUnavailable)) => Err(SyncError::CredentialUnavailable),
            Err(error) => {
                tracing::error!(%error, "asking the host for the credential failed");
                Err(SyncError::CredentialUnavailable)
            }
        }
    }

    /// Sends `request`, retrying transport failures, 429 and 503 `overloaded` up to `max_attempts` sends. `op` names the
    /// operation in logs. A 401 rotates the session's tokens and repeats the request once, outside `max_attempts`.
    pub async fn send(&self, op: &'static str, request: Request) -> Result<WireResponse, Mapped> {
        self.run(op, request, Auth::Session, None).await
    }

    /// `send` without credential and without token rotation: the sign-in routes and the rotation itself.
    pub(crate) async fn send_anonymous(
        &self,
        op: &'static str,
        request: Request,
    ) -> Result<WireResponse, Mapped> {
        self.run(op, request, Auth::Anonymous, None).await
    }

    /// `send_anonymous` for a route that reads some refusals itself: `refusal` sees each error answer first.
    pub(crate) async fn send_anonymous_reading(
        &self,
        op: &'static str,
        request: Request,
        refusal: Refusal,
    ) -> Result<WireResponse, Mapped> {
        self.run(op, request, Auth::Anonymous, Some(refusal)).await
    }

    /// `send` that also gives the status of the error answer (`None` when no answer arrived): the block `PUT`
    /// retries a 5xx through the upload planner and stops on any other refusal.
    pub(crate) async fn send_keeping_status(
        &self,
        op: &'static str,
        request: Request,
    ) -> Result<WireResponse, (Mapped, Option<u16>)> {
        self.attempts(op, request, Auth::Session, None)
            .await
            .map_err(|failure| (failure.mapped, failure.status))
    }

    async fn run(
        &self,
        op: &'static str,
        request: Request,
        auth: Auth,
        refusal: Option<Refusal>,
    ) -> Result<WireResponse, Mapped> {
        self.attempts(op, request, auth, refusal)
            .await
            .map_err(|failure| failure.mapped)
    }

    async fn attempts(
        &self,
        op: &'static str,
        request: Request,
        auth: Auth,
        refusal: Option<Refusal>,
    ) -> Result<WireResponse, Failure> {
        let max_attempts = request.max_attempts.max(1);
        let mut attempt = 0;
        let mut rotated = false;
        loop {
            attempt += 1;
            self.check_for(auth).map_err(Failure::error)?;
            // Read before the credential: a rotation that finishes in between only makes the next step a no-op.
            let generation = self.generation.load(Ordering::Acquire);
            let failure = match self.send_once(&request, auth, refusal).await {
                Ok(response) => return Ok(response),
                Err(failure) => failure,
            };
            if let Mapped::Error(error) = &failure.mapped {
                self.note_failure(op, attempt, &failure, error);
                if auth == Auth::Session && *error == SyncError::Unauthorized && !rotated {
                    self.renew(generation).await.map_err(Failure::error)?;
                    rotated = true;
                    attempt -= 1;
                    continue;
                }
                if error.is_retryable() && attempt < max_attempts {
                    let delay = self.delay_for(error, attempt);
                    let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
                    let (status, request_id) = (failure.status, failure.request_id.as_deref());
                    // A 429 or 503 `overloaded` is the server pacing its clients, not a fault: no warning.
                    if matches!(error, SyncError::RateLimited { .. }) {
                        tracing::info!(
                            op,
                            attempt,
                            status,
                            request_id,
                            delay_ms,
                            "retrying request"
                        );
                    } else {
                        tracing::warn!(
                            op,
                            attempt,
                            status,
                            request_id,
                            delay_ms,
                            "retrying request"
                        );
                    }
                    self.sleep(delay, failure.mapped)
                        .await
                        .map_err(Failure::unanswered)?;
                    continue;
                }
            }
            return Err(failure);
        }
    }

    async fn send_once(
        &self,
        request: &Request,
        auth: Auth,
        refusal: Option<Refusal>,
    ) -> Result<WireResponse, Failure> {
        let sent = tokio::select! {
            biased;
            () = self.cancel.cancelled() => return Err(Failure::error(SyncError::Cancelled)),
            sent = self.transmit(request, auth) => sent,
        };
        let response = sent.map_err(Failure::error)?;
        if (200..300).contains(&response.status) {
            return Ok(response);
        }
        let headers: Vec<(&str, &str)> = response
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let mapped = match refusal.and_then(|read| read(response.status, &response.body)) {
            Some(error) => Mapped::Error(error),
            None => map_problem(response.status, &headers, &response.body),
        };
        Err(Failure {
            mapped,
            status: Some(response.status),
            request_id: response
                .header("x-request-id")
                .and_then(CorrelationId::parse)
                .map(|id| id.to_string()),
        })
    }

    /// The credential is read only while no rotation is in flight, so no request carries a new access token
    /// before the host stored it. Without a credential nothing is sent.
    async fn transmit(&self, request: &Request, auth: Auth) -> Result<WireResponse, SyncError> {
        let bearer = match auth {
            Auth::Session => {
                let _idle = self.refresh_gate.read().await;
                Some(self.credential().await?.access)
            }
            Auth::Anonymous => None,
        };
        self.transport
            .send(WireRequest {
                method: request.method,
                target: self.target_of(request, auth),
                headers: request.headers.clone(),
                bearer,
                body: request.body.clone(),
            })
            .await
            .map_err(SyncError::Transport)
    }

    /// Stops the account's work on `account_not_active`; logs an answer the table does not know.
    fn note_failure(&self, op: &'static str, attempt: u32, failure: &Failure, error: &SyncError) {
        match error {
            SyncError::AccountNotActive => self.account_stopped.store(true, Ordering::Release),
            SyncError::Unexpected { code, request_id } => tracing::error!(
                op,
                attempt,
                status = failure.status,
                request_id = request_id.as_deref().or(failure.request_id.as_deref()),
                code = %code,
                "unexpected server answer"
            ),
            _ => {}
        }
    }

    fn delay_for(&self, error: &SyncError, attempt: u32) -> Duration {
        let wait = match error {
            SyncError::RateLimited {
                retry_after: Some(retry_after),
            } => *retry_after,
            _ => self.policy.backoff(attempt),
        };
        wait.saturating_add(jitter(self.policy.base))
    }

    /// Rests for `delay` on the injected clock; `Cancelled` ends it early. A delay beyond the clock's range
    /// cannot be waited and is reported as `Cancelled`.
    pub(crate) async fn pause(&self, delay: Duration) -> Result<(), SyncError> {
        if delay.is_zero() {
            return self.check();
        }
        self.sleep(delay, Mapped::Error(SyncError::Cancelled))
            .await
            .map_err(|mapped| match mapped {
                Mapped::Error(error) => error,
                Mapped::Planner(_) => SyncError::Cancelled,
            })
    }

    /// Sleeps on the injected clock; `last` is what the caller gets when the delay cannot be waited at all.
    async fn sleep(&self, delay: Duration, last: Mapped) -> Result<(), Mapped> {
        let Some(at) = self.clock.monotonic().checked_add(delay) else {
            return Err(last);
        };
        let slept = tokio::select! {
            biased;
            () = self.cancel.cancelled() => return Err(Mapped::Error(SyncError::Cancelled)),
            slept = self.clock.sleep_until_monotonic(at) => slept,
        };
        slept.map_err(|_| Mapped::Error(SyncError::Cancelled))
    }
}

/// A request that did not end in 2xx: what the wire table (or the transport) made of it, plus log fields.
struct Failure {
    mapped: Mapped,
    status: Option<u16>,
    request_id: Option<String>,
}

impl Failure {
    fn error(error: SyncError) -> Self {
        Self::unanswered(Mapped::Error(error))
    }

    fn unanswered(mapped: Mapped) -> Self {
        Self {
            mapped,
            status: None,
            request_id: None,
        }
    }
}
