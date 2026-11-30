//! The public URL check (observability "Public URL"): `public_url` is `https`, its name resolves from inside the
//! api container, and the handshake to it negotiates TLS 1.3 and HTTP/2. Every fault is a Fail.

use std::time::Duration;

use contracts::{DoctorCheck, DoctorContext, DoctorTag, Finding, FindingLevel, async_trait};
use rustls::ProtocolVersion;

use super::connect::{self, ConnectFault, H2, ProbeTls, Target, UrlFault};

/// How far the public URL got: a fault of the URL or of the connection, or the negotiated session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Reached {
    Url(UrlFault),
    Connect {
        authority: String,
        fault: ConnectFault,
    },
    Negotiated {
        authority: String,
        version: Option<ProtocolVersion>,
        alpn: Option<Vec<u8>>,
    },
}

pub struct PublicUrlCheck {
    public_url: String,
    tls: ProbeTls,
    timeout: Duration,
}

impl PublicUrlCheck {
    /// `timeout` bounds the resolution, connection and handshake together.
    pub fn new(public_url: impl Into<String>, tls: ProbeTls, timeout: Duration) -> Self {
        PublicUrlCheck {
            public_url: public_url.into(),
            tls,
            timeout,
        }
    }

    async fn reach(&self) -> Reached {
        let target: Target = match connect::target(&self.public_url) {
            Ok(target) => target,
            Err(fault) => return Reached::Url(fault),
        };
        match connect::connect(&target, &self.tls, self.timeout).await {
            Ok(session) => Reached::Negotiated {
                version: session.version(),
                alpn: session.alpn(),
                authority: target.authority,
            },
            Err(fault) => Reached::Connect {
                authority: target.authority,
                fault,
            },
        }
    }
}

fn fail(message: String, remedy: &str) -> Finding {
    Finding {
        level: FindingLevel::Fail,
        message,
        remedy: remedy.to_owned(),
    }
}

/// The findings of one attempt. The raw `public_url` is never printed: only its parsed authority, which holds
/// no user info.
pub(super) fn findings(reached: &Reached, timeout: Duration) -> Vec<Finding> {
    match reached {
        Reached::Url(UrlFault::NotHttps) => vec![fail(
            "the public URL is not https".to_owned(),
            "set `public_url` to the https:// address users open, served by the TLS reverse proxy",
        )],
        Reached::Url(UrlFault::NotAnOrigin) => vec![fail(
            "the public URL is not an https origin (https://host[:port])".to_owned(),
            "set `public_url` to https://host[:port], with no path, query or user info",
        )],
        Reached::Connect { authority, fault } => vec![connect_fault(authority, fault, timeout)],
        Reached::Negotiated {
            authority,
            version,
            alpn,
        } => negotiated(authority, *version, alpn.as_deref()),
    }
}

fn connect_fault(authority: &str, fault: &ConnectFault, timeout: Duration) -> Finding {
    match fault {
        ConnectFault::NoTrust(reason) => fail(
            reason.clone(),
            "install the CA certificates in the api container (`ca-certificates`), or point `SSL_CERT_DIR` / `SSL_CERT_FILE` at the CA that signs the public URL's certificate",
        ),
        ConnectFault::Unresolved(reason) => fail(
            format!(
                "name resolution failed: the public URL host of `{authority}` does not resolve from inside the api container ({reason})"
            ),
            "add a DNS record for the public host, or make it resolve inside the container (hairpin NAT, or an `extra_hosts` entry that points at the reverse proxy)",
        ),
        ConnectFault::Unreachable(reason) => fail(
            format!("the public URL `{authority}` resolves but refuses the connection ({reason})"),
            "start the reverse proxy and let the api container reach its https port",
        ),
        ConnectFault::Handshake(reason) => fail(
            format!("the TLS handshake to the public URL `{authority}` failed ({reason})"),
            "serve a certificate the api container trusts and enable TLS 1.3 on the reverse proxy",
        ),
        ConnectFault::TimedOut => fail(
            format!(
                "the public URL `{authority}` did not complete name resolution, connection and TLS handshake within {} s",
                timeout.as_secs()
            ),
            "check that the reverse proxy is up and reachable from inside the api container",
        ),
    }
}

fn negotiated(
    authority: &str,
    version: Option<ProtocolVersion>,
    alpn: Option<&[u8]>,
) -> Vec<Finding> {
    let mut faults = Vec::new();
    if version != Some(ProtocolVersion::TLSv1_3) {
        faults.push(fail(
            format!(
                "the TLS version of the public URL `{authority}` is {}, not TLS 1.3",
                connect::version_name(version)
            ),
            "enable TLS 1.3 on the reverse proxy (the release Caddyfile does; nginx: `ssl_protocols TLSv1.3;`)",
        ));
    }
    if alpn != Some(H2) {
        let offered = alpn.map_or_else(
            || "no protocol".to_owned(),
            |name| String::from_utf8_lossy(name).into_owned(),
        );
        faults.push(fail(
            format!(
                "the public URL `{authority}` does not negotiate HTTP/2 (ALPN chose {offered})"
            ),
            "enable HTTP/2 on the reverse proxy (the release Caddyfile does; nginx: `http2 on;`)",
        ));
    }
    if faults.is_empty() {
        faults.push(Finding {
            level: FindingLevel::Ok,
            message: format!(
                "the public URL `{authority}` is https, resolves, and negotiates TLS 1.3 and HTTP/2"
            ),
            remedy: String::new(),
        });
    }
    faults
}

#[async_trait]
impl DoctorCheck for PublicUrlCheck {
    fn name(&self) -> &'static str {
        "public_url"
    }

    /// Not `pre-flight`: the reverse proxy must be running.
    fn tags(&self) -> &[DoctorTag] {
        &[]
    }

    async fn run(&self, _ctx: &DoctorContext) -> Vec<Finding> {
        findings(&self.reach().await, self.timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(10);
    const AUTHORITY: &str = "cloud.example.org";

    fn negotiated_with(version: ProtocolVersion, alpn: &[u8]) -> Reached {
        Reached::Negotiated {
            authority: AUTHORITY.to_owned(),
            version: Some(version),
            alpn: Some(alpn.to_vec()),
        }
    }

    fn connect_failed(fault: ConnectFault) -> Reached {
        Reached::Connect {
            authority: AUTHORITY.to_owned(),
            fault,
        }
    }

    #[test]
    fn tls_1_3_with_h2_is_one_ok_finding() {
        // Arrange
        let reached = negotiated_with(ProtocolVersion::TLSv1_3, b"h2");

        // Act
        let found = findings(&reached, TIMEOUT);

        // Assert
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].level, FindingLevel::Ok);
    }

    #[test]
    fn every_fault_is_a_fail_whose_message_names_it_and_whose_remedy_names_the_change() {
        // Arrange
        let cases = [
            (Reached::Url(UrlFault::NotHttps), "https", "public_url"),
            (Reached::Url(UrlFault::NotAnOrigin), "https", "public_url"),
            (
                connect_failed(ConnectFault::Unresolved("no such host".to_owned())),
                "name resolution",
                "DNS",
            ),
            (
                connect_failed(ConnectFault::Unreachable("refused".to_owned())),
                "refuses",
                "reverse proxy",
            ),
            (
                connect_failed(ConnectFault::Handshake("unknown issuer".to_owned())),
                "TLS handshake",
                "TLS 1.3",
            ),
            (
                connect_failed(ConnectFault::TimedOut),
                "within 10 s",
                "reverse proxy",
            ),
            (
                negotiated_with(ProtocolVersion::TLSv1_2, b"h2"),
                "TLS 1.2, not TLS 1.3",
                "TLS 1.3",
            ),
            (
                negotiated_with(ProtocolVersion::TLSv1_3, b"http/1.1"),
                "HTTP/2",
                "HTTP/2",
            ),
        ];

        for (reached, message, remedy) in cases {
            // Act
            let found = findings(&reached, TIMEOUT);

            // Assert
            assert_eq!(found.len(), 1, "{reached:?}");
            assert_eq!(found[0].level, FindingLevel::Fail, "{reached:?}");
            assert!(found[0].message.contains(message), "{}", found[0].message);
            assert!(found[0].remedy.contains(remedy), "{}", found[0].remedy);
        }
    }

    #[test]
    fn tls_1_2_without_alpn_gives_both_faults() {
        // Arrange
        let reached = Reached::Negotiated {
            authority: AUTHORITY.to_owned(),
            version: Some(ProtocolVersion::TLSv1_2),
            alpn: None,
        };

        // Act
        let found = findings(&reached, TIMEOUT);

        // Assert
        let messages: Vec<&str> = found.iter().map(|item| item.message.as_str()).collect();
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|item| item.level == FindingLevel::Fail));
        assert!(messages[0].contains("TLS 1.2") && messages[1].contains("no protocol"));
    }
}
