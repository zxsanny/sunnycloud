//! [`CheckIn`]: the call of D14 to this machine's own check-in address, every minute (AC-8 to AC-11). "All well" is a
//! `POST` to the address; a failure is a `POST` to `<address>/fail` with the alarm codes and counts as text, the
//! convention of dead man's switch services (hosted or self-hosted), which alert on a failure and on silence. With
//! no address nothing is sent anywhere (AC-10). A failed call is logged and the next minute's call is made as usual;
//! the time of the last successful one is kept for the status (AC-11). The address is this machine's own, from its
//! own secret file; it is never logged, since it is the check's secret. HTTPS only, plain HTTP to a loopback host
//! for tests; no redirect, no proxy.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::CheckInOutcome;
use reqwest::{Client, Url, redirect};
use rustls::ClientConfig;
use rustls::crypto::ring;
use rustls_platform_verifier::Verifier;
use sc_clock::{Clock, Timestamp};
use sc_observability::{log_info, log_warn};

use super::CheckInMessage;

/// A check-in that does not answer within this is a failed one; the next comes a minute later.
const CALL_LIMIT: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum CheckInSetupError {
    #[error("the check-in address is not an https address")]
    Invalid,
    #[error("plain http is taken for a loopback host only")]
    PlainHttp,
    #[error("the check-in client could not be built")]
    Client(#[source] Box<dyn std::error::Error + Send + Sync>),
}

pub struct CheckIn {
    target: Option<(Client, Url)>,
    clock: Arc<dyn Clock>,
    last_success: Mutex<Option<Timestamp>>,
    /// The last call failed: repeats are logged at info, so an outage of the service is one warning.
    failing: AtomicBool,
}

impl CheckIn {
    /// `address` is this machine's check-in address, `None` (or blank) when the owner set none. Opens no socket.
    pub fn new(address: Option<&str>, clock: Arc<dyn Clock>) -> Result<Self, CheckInSetupError> {
        let target = match address.map(str::trim).filter(|address| !address.is_empty()) {
            None => None,
            Some(address) => Some(target(address)?),
        };
        Ok(CheckIn {
            target,
            clock,
            last_success: Mutex::new(None),
            failing: AtomicBool::new(false),
        })
    }

    /// When a check-in last succeeded on this machine's clock; `None` before the first.
    pub fn last_success(&self) -> Option<Timestamp> {
        *self
            .last_success
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends `message`; never retried here.
    pub async fn send(&self, message: &CheckInMessage) -> CheckInOutcome {
        let Some((client, address)) = &self.target else {
            return CheckInOutcome::NotConfigured;
        };
        let (url, body) = match message {
            CheckInMessage::AllWell => (address.clone(), String::new()),
            CheckInMessage::Failure(text) => (fail_url(address), text.clone()),
        };
        let sent = client.post(url).body(body).send().await;
        match sent.map(|answer| answer.status()) {
            Ok(status) if status.is_success() => {
                *self
                    .last_success
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(self.clock.now_utc());
                self.failing.store(false, Ordering::Relaxed);
                CheckInOutcome::Sent
            }
            Ok(status) => {
                let status = status.as_u16();
                if self.failing.swap(true, Ordering::Relaxed) {
                    log_info!(
                        "check-in refused",
                        err_code = "check_in_failed",
                        status = status
                    );
                } else {
                    log_warn!(
                        "check-in refused",
                        err_code = "check_in_failed",
                        status = status
                    );
                }
                CheckInOutcome::Failed
            }
            Err(error) => {
                // reqwest's error names the URL, which is the check's secret: only its kind is logged.
                let kind = if error.is_timeout() {
                    "timeout"
                } else if error.is_connect() {
                    "connect"
                } else {
                    "request"
                };
                if self.failing.swap(true, Ordering::Relaxed) {
                    log_info!(
                        "check-in not sent",
                        err_code = "check_in_failed",
                        kind = kind
                    );
                } else {
                    log_warn!(
                        "check-in not sent",
                        err_code = "check_in_failed",
                        kind = kind
                    );
                }
                CheckInOutcome::Failed
            }
        }
    }
}

/// `<address>/fail`, keeping any query.
fn fail_url(address: &Url) -> Url {
    let mut url = address.clone();
    let path = format!("{}/fail", address.path().trim_end_matches('/'));
    url.set_path(&path);
    url
}

fn target(address: &str) -> Result<(Client, Url), CheckInSetupError> {
    let url = Url::parse(address).map_err(|_| CheckInSetupError::Invalid)?;
    let host = url.host_str().ok_or(CheckInSetupError::Invalid)?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let loopback = bare == "localhost"
        || bare
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    match url.scheme() {
        "https" => {}
        "http" if loopback => {}
        "http" => return Err(CheckInSetupError::PlainHttp),
        _ => return Err(CheckInSetupError::Invalid),
    }
    Ok((client().map_err(CheckInSetupError::Client)?, url))
}

fn client() -> Result<Client, Box<dyn std::error::Error + Send + Sync>> {
    let provider = Arc::new(ring::default_provider());
    let verifier = Verifier::new(Arc::clone(&provider))?;
    // `dangerous()` is rustls's name for installing any verifier; this one is the platform verifier.
    let mut tls = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Client::builder()
        .tls_backend_preconfigured(tls)
        .http1_only()
        .redirect(redirect::Policy::none())
        .no_proxy()
        .timeout(CALL_LIMIT)
        .build()?)
}

#[cfg(test)]
#[path = "sender_tests.rs"]
mod tests;
