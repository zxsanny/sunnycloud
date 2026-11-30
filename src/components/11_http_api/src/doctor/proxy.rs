//! The proxy check (observability "Proxy"): the trusted-proxy list is not empty, and a 3 MiB request body sent to
//! the public URL passes the operator's proxy (the nginx default of 1 MB answers 413 to every 2 MiB block).
//!
//! The probe (decision D19, `_docs/02_task_plans/az-4023-doctor/decisions.md`) is an unauthenticated
//! `POST /api/v1/commits` that declares and sends a 3 MiB body. The route's class allows 4 MiB and auth runs
//! before the body limit, so the API answers 401 without reading the body and nothing is created: a 413 can only
//! be the proxy's. A 413 that is the API's own `size_too_large` problem is told apart and not blamed on the proxy.

use std::time::Duration;

use contracts::{DoctorCheck, DoctorContext, DoctorTag, Finding, FindingLevel, async_trait};
use http_body_util::{BodyExt, Full, Limited};
use hyper::Request;
use hyper::body::Bytes;
use hyper::client::conn::http2;
use hyper_util::rt::{TokioExecutor, TokioIo};

use super::connect::{self, ConnectFault, H2, ProbeTls, Target, UrlFault};

/// 3 MiB: above nginx's 1 MB default and the 2 MiB block, below the 4 MiB of the probe route's class.
const PROBE_BYTES: usize = 3 << 20;
/// A Commit-class route (4 MiB) that refuses an unauthenticated caller before reading the body (D19).
const PROBE_PATH: &str = "/api/v1/commits";
/// The most of an answer body read to tell the API's own 413 from the proxy's.
const ANSWER_READ_LIMIT: usize = 16 << 10;
const PROBLEM_JSON: &str = "application/problem+json";
const API_SIZE_CODE: &str = "size_too_large";
const PAYLOAD_TOO_LARGE: u16 = 413;

/// What the probe saw: the status of the answer, or why it could not be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Probe {
    Answered { status: u16, api_limit: bool },
    NotSent(String),
}

pub struct ProxyCheck {
    public_url: String,
    trusted_proxies: usize,
    tls: ProbeTls,
    timeout: Duration,
}

impl ProxyCheck {
    /// `timeout` bounds the connection and, separately, the probe request.
    pub fn new(
        public_url: impl Into<String>,
        trusted_proxies: &[String],
        tls: ProbeTls,
        timeout: Duration,
    ) -> Self {
        ProxyCheck {
            public_url: public_url.into(),
            trusted_proxies: trusted_proxies.len(),
            tls,
            timeout,
        }
    }

    async fn probe(&self) -> Probe {
        let target = match connect::target(&self.public_url) {
            Ok(target) => target,
            Err(UrlFault::NotHttps) => {
                return Probe::NotSent("the public URL is not https".to_owned());
            }
            Err(UrlFault::NotAnOrigin) => {
                return Probe::NotSent("the public URL is not an https origin".to_owned());
            }
        };
        let session = match connect::connect(&target, &self.tls, self.timeout).await {
            Ok(session) => session,
            Err(fault) => return Probe::NotSent(not_connected(&fault)),
        };
        if session.alpn().as_deref() != Some(H2) {
            return Probe::NotSent("the public URL does not negotiate HTTP/2".to_owned());
        }
        tokio::time::timeout(self.timeout, send(&target, session))
            .await
            .unwrap_or_else(|_| {
                Probe::NotSent(format!("no answer within {} s", self.timeout.as_secs()))
            })
    }
}

fn not_connected(fault: &ConnectFault) -> String {
    match fault {
        ConnectFault::NoTrust(_) => "the api container trusts no CA".to_owned(),
        ConnectFault::Unresolved(_) => "the public URL does not resolve".to_owned(),
        ConnectFault::Unreachable(_) => "the public URL refuses the connection".to_owned(),
        ConnectFault::Handshake(_) => "the TLS handshake to the public URL failed".to_owned(),
        ConnectFault::TimedOut => "the public URL did not answer the connection in time".to_owned(),
    }
}

/// Sends the probe on its own HTTP/2 connection, which ends when this returns. No credential, cookie or
/// configured value is sent.
async fn send(target: &Target, session: connect::Session) -> Probe {
    let (mut sender, connection) =
        match http2::handshake(TokioExecutor::new(), TokioIo::new(session.stream)).await {
            Ok(pair) => pair,
            Err(error) => return Probe::NotSent(format!("HTTP/2 setup failed ({error})")),
        };
    // A connection error ends `send_request` below with that error, which becomes the finding; the task is
    // aborted once the answer is read so no connection outlives the probe.
    let driver = AbortOnDrop(tokio::spawn(connection));
    let request = Request::post(format!("https://{}{PROBE_PATH}", target.authority))
        .header("content-type", "application/json")
        .header("content-length", PROBE_BYTES)
        .header("user-agent", "sunnycloud-doctor")
        // JSON whitespace: harmless if anything ever read it.
        .body(Full::new(Bytes::from(vec![b' '; PROBE_BYTES])));
    let request = match request {
        Ok(request) => request,
        Err(error) => {
            return Probe::NotSent(format!("the probe request cannot be built ({error})"));
        }
    };
    let answer = match sender.send_request(request).await {
        Ok(answer) => answer,
        Err(error) => return Probe::NotSent(format!("the probe request failed ({error})")),
    };
    let status = answer.status().as_u16();
    let problem = answer
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with(PROBLEM_JSON));
    let api_limit = status == PAYLOAD_TOO_LARGE && problem && {
        let body = Limited::new(answer.into_body(), ANSWER_READ_LIMIT)
            .collect()
            .await;
        // An unreadable body is not the API's problem document, so the 413 stays the proxy's.
        body.is_ok_and(|body| String::from_utf8_lossy(&body.to_bytes()).contains(API_SIZE_CODE))
    };
    drop(driver);
    Probe::Answered { status, api_limit }
}

struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn finding(level: FindingLevel, message: String, remedy: &str) -> Finding {
    Finding {
        level,
        message,
        remedy: remedy.to_owned(),
    }
}

/// The trusted-proxy finding: only the count is printed.
pub(super) fn trusted(count: usize) -> Finding {
    if count == 0 {
        finding(
            FindingLevel::Warn,
            "the trusted-proxy list is empty: all clients share one address (the proxy's), so rate limits and the audit log cannot tell them apart".to_owned(),
            "set `SUNNYCLOUD_TRUSTED_PROXIES` to the reverse proxy's address range (for example 172.18.0.0/16)",
        )
    } else {
        finding(
            FindingLevel::Ok,
            format!("{count} trusted proxy range(s) configured"),
            "",
        )
    }
}

/// The probe finding. A proxy 413 is a Fail: every upload block is refused the same way.
pub(super) fn probed(probe: &Probe) -> Finding {
    match probe {
        Probe::Answered {
            status: PAYLOAD_TOO_LARGE,
            api_limit: false,
        } => finding(
            FindingLevel::Fail,
            "the reverse proxy rejected a 3 MiB request body to the public URL with 413 (Payload Too Large)".to_owned(),
            "raise the proxy body limit to at least 64 GiB (nginx: `client_max_body_size 64g;`, Caddy: `request_body { max_size 64GiB }`)",
        ),
        Probe::Answered {
            status: PAYLOAD_TOO_LARGE,
            api_limit: true,
        } => finding(
            FindingLevel::Warn,
            "the 3 MiB probe reached the API, which refused it by its own body limit, so the proxy limit was not measured".to_owned(),
            "run doctor against the release build; the probe route must refuse an unauthenticated caller before its body limit",
        ),
        Probe::Answered { status, .. } if *status >= 500 => finding(
            FindingLevel::Warn,
            format!("the 3 MiB probe passed the proxy, but the answer was {status}"),
            "check that the reverse proxy reaches the api container (`docker compose ps`, the proxy log)",
        ),
        Probe::Answered { status, .. } => finding(
            FindingLevel::Ok,
            format!("a 3 MiB request body passed the reverse proxy (answered {status})"),
            "",
        ),
        Probe::NotSent(reason) => finding(
            FindingLevel::Warn,
            format!("the 3 MiB proxy probe could not be sent: {reason}"),
            "fix the public URL finding, then run doctor again",
        ),
    }
}

#[async_trait]
impl DoctorCheck for ProxyCheck {
    fn name(&self) -> &'static str {
        "proxy"
    }

    /// Not `pre-flight`: the reverse proxy must be running.
    fn tags(&self) -> &[DoctorTag] {
        &[]
    }

    async fn run(&self, _ctx: &DoctorContext) -> Vec<Finding> {
        vec![trusted(self.trusted_proxies), probed(&self.probe().await)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_trusted_proxy_list_warns_that_all_clients_share_one_address() {
        // Arrange
        let (empty, configured) = (0, 2);

        // Act
        let (warned, fine) = (trusted(empty), trusted(configured));

        // Assert
        assert_eq!(warned.level, FindingLevel::Warn);
        assert!(warned.message.contains("all clients share one address"));
        assert!(warned.remedy.contains("SUNNYCLOUD_TRUSTED_PROXIES"));
        assert_eq!(fine.level, FindingLevel::Ok);
    }

    #[test]
    fn a_proxy_413_is_a_fail_naming_413_and_the_proxy_body_limit() {
        // Arrange
        let probe = Probe::Answered {
            status: 413,
            api_limit: false,
        };

        // Act
        let found = probed(&probe);

        // Assert
        assert_eq!(found.level, FindingLevel::Fail);
        assert!(found.message.contains("413"));
        assert!(
            found.remedy.contains("client_max_body_size") && found.remedy.contains("body limit")
        );
    }

    #[test]
    fn the_apis_own_413_a_5xx_and_an_unsent_probe_warn_and_any_other_answer_is_ok() {
        // Arrange
        let cases = [
            (
                Probe::Answered {
                    status: 413,
                    api_limit: true,
                },
                FindingLevel::Warn,
            ),
            (
                Probe::Answered {
                    status: 502,
                    api_limit: false,
                },
                FindingLevel::Warn,
            ),
            (
                Probe::NotSent("the public URL does not resolve".to_owned()),
                FindingLevel::Warn,
            ),
            (
                Probe::Answered {
                    status: 401,
                    api_limit: false,
                },
                FindingLevel::Ok,
            ),
            (
                Probe::Answered {
                    status: 426,
                    api_limit: false,
                },
                FindingLevel::Ok,
            ),
        ];

        for (probe, level) in cases {
            // Act
            let found = probed(&probe);

            // Assert
            assert_eq!(found.level, level, "{probe:?}");
            assert!(
                level == FindingLevel::Ok || !found.remedy.is_empty(),
                "{probe:?}"
            );
        }
    }
}
