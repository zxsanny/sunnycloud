//! The one way both doctor checks reach the public URL: parse it as an `https` origin, resolve its name, open a
//! TCP connection and run a real TLS handshake that offers TLS 1.3 and 1.2 and ALPN `h2` and `http/1.1`, so
//! the caller can read what the operator's proxy actually negotiated.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::http::Uri;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ProtocolVersion};
use rustls_platform_verifier::Verifier;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

const HTTPS: &str = "https";
const HTTPS_PORT: u16 = 443;
pub(super) const H2: &[u8] = b"h2";
const HTTP1: &[u8] = b"http/1.1";

/// The TLS client of the probes: the platform verifier, so a certificate counts as trusted exactly when the
/// api container trusts it. TLS 1.2 is offered too, so a proxy that stops at 1.2 is reported by version instead
/// of as a bare handshake failure.
///
/// A client that cannot be built (no CA in the container) is kept as its error: each probe reports it as a
/// finding, so building the doctor list never fails on it and the other checks still run.
#[derive(Clone)]
pub struct ProbeTls(Result<Arc<ClientConfig>, ProbeTlsError>);

#[derive(Debug, Clone, thiserror::Error)]
pub enum ProbeTlsError {
    /// The platform store and the extra roots gave no usable CA.
    #[error("the api container trusts no CA ({0})")]
    NoTrust(rustls::Error),
    #[error("the TLS client of the doctor probes cannot be built ({0})")]
    Client(rustls::Error),
}

impl ProbeTls {
    /// `extra_roots` are trusted in addition to the system store; the release path passes none.
    pub fn new(extra_roots: Vec<CertificateDer<'static>>) -> Self {
        ProbeTls(client(extra_roots).map(Arc::new))
    }

    /// Why the client could not be built; `None` when it was.
    pub fn error(&self) -> Option<&ProbeTlsError> {
        self.0.as_ref().err()
    }
}

fn client(extra_roots: Vec<CertificateDer<'static>>) -> Result<ClientConfig, ProbeTlsError> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = Verifier::new_with_extra_roots(extra_roots, Arc::clone(&provider))
        .map_err(ProbeTlsError::NoTrust)?;
    // `dangerous()` is rustls's name for installing any verifier; this one is the platform verifier.
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(ProbeTlsError::Client)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    config.alpn_protocols = vec![H2.to_vec(), HTTP1.to_vec()];
    Ok(config)
}

/// Why `public_url` is not a target the probes can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UrlFault {
    NotHttps,
    NotAnOrigin,
}

/// The parsed public URL. `authority` holds no user info, so it may be printed.
#[derive(Debug, Clone)]
pub(super) struct Target {
    pub(super) authority: String,
    host: String,
    port: u16,
    name: ServerName<'static>,
}

/// The `https` origin of `public_url` (at most one trailing slash, as `HttpServer::new` accepts it).
pub(super) fn target(public_url: &str) -> Result<Target, UrlFault> {
    let text = public_url.strip_suffix('/').unwrap_or(public_url);
    let uri: Uri = text.parse().map_err(|_| UrlFault::NotAnOrigin)?;
    match uri.scheme_str() {
        Some(scheme) if scheme.eq_ignore_ascii_case(HTTPS) => {}
        Some(_) => return Err(UrlFault::NotHttps),
        None => return Err(UrlFault::NotAnOrigin),
    }
    let authority = uri.authority().ok_or(UrlFault::NotAnOrigin)?;
    if authority.as_str().contains('@') || uri.path() != "/" || uri.query().is_some() {
        return Err(UrlFault::NotAnOrigin);
    }
    let host = authority
        .host()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let name = ServerName::try_from(host.clone()).map_err(|_| UrlFault::NotAnOrigin)?;
    Ok(Target {
        authority: authority.as_str().to_ascii_lowercase(),
        host,
        port: authority.port_u16().unwrap_or(HTTPS_PORT),
        name,
    })
}

/// Why no TLS session to the public URL was opened. The texts are the system's error messages, which name
/// addresses and certificate problems, never a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ConnectFault {
    /// The TLS client could not be built (see [`ProbeTls`]); nothing was sent.
    NoTrust(String),
    Unresolved(String),
    Unreachable(String),
    Handshake(String),
    TimedOut,
}

/// A TLS session to the public URL and what it negotiated.
pub(super) struct Session {
    pub(super) stream: TlsStream<TcpStream>,
}

impl Session {
    pub(super) fn version(&self) -> Option<ProtocolVersion> {
        self.stream.get_ref().1.protocol_version()
    }

    pub(super) fn alpn(&self) -> Option<Vec<u8>> {
        self.stream.get_ref().1.alpn_protocol().map(<[u8]>::to_vec)
    }
}

/// Resolves, connects and runs the TLS handshake, all within `timeout`.
pub(super) async fn connect(
    target: &Target,
    tls: &ProbeTls,
    timeout: Duration,
) -> Result<Session, ConnectFault> {
    let config = tls
        .0
        .as_ref()
        .map_err(|error| ConnectFault::NoTrust(error.to_string()))?;
    tokio::time::timeout(timeout, connect_unbounded(target, config))
        .await
        .unwrap_or(Err(ConnectFault::TimedOut))
}

async fn connect_unbounded(
    target: &Target,
    config: &Arc<ClientConfig>,
) -> Result<Session, ConnectFault> {
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((target.host.as_str(), target.port))
        .await
        .map_err(|error| ConnectFault::Unresolved(error.to_string()))?
        .collect();
    if addresses.is_empty() {
        return Err(ConnectFault::Unresolved("no address".to_owned()));
    }
    let mut refused = Vec::new();
    let mut tcp = None;
    for address in addresses {
        match TcpStream::connect(address).await {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(error) => refused.push(format!("{address}: {error}")),
        }
    }
    let tcp = tcp.ok_or_else(|| ConnectFault::Unreachable(refused.join("; ")))?;
    let stream = TlsConnector::from(Arc::clone(config))
        .connect(target.name.clone(), tcp)
        .await
        .map_err(|error| ConnectFault::Handshake(error.to_string()))?;
    Ok(Session { stream })
}

/// `TLS 1.3` rather than rustls's `TLSv1_3`; `None` (no session) never reaches a message.
pub(super) fn version_name(version: Option<ProtocolVersion>) -> String {
    match version {
        Some(ProtocolVersion::TLSv1_3) => "TLS 1.3".to_owned(),
        Some(ProtocolVersion::TLSv1_2) => "TLS 1.2".to_owned(),
        Some(other) => format!("{other:?}"),
        None => "no TLS version".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_https_origin_parses_with_its_default_or_spelled_port() {
        // Arrange
        let urls = [
            ("https://cloud.example.org", "cloud.example.org", 443),
            (
                "https://Cloud.Example.org:8443/",
                "cloud.example.org:8443",
                8443,
            ),
            ("https://[::1]:9443", "[::1]:9443", 9443),
        ];

        for (url, authority, port) in urls {
            // Act
            let parsed = target(url);

            // Assert
            let parsed = parsed.unwrap_or_else(|fault| panic!("{url}: {fault:?}"));
            assert_eq!((parsed.authority.as_str(), parsed.port), (authority, port));
        }
    }

    #[test]
    fn a_root_that_does_not_parse_keeps_the_client_as_a_no_trust_error_instead_of_failing() {
        // Arrange
        let broken = vec![CertificateDer::from(vec![1, 2, 3])];

        // Act
        let tls = ProbeTls::new(broken);

        // Assert
        assert!(
            matches!(tls.error(), Some(ProbeTlsError::NoTrust(_))),
            "{:?}",
            tls.error()
        );
        assert!(ProbeTls::new(Vec::new()).error().is_none());
    }

    #[test]
    fn a_plain_http_url_is_not_https_and_anything_but_an_origin_is_refused() {
        // Arrange
        let cases = [
            ("http://cloud.example.org", UrlFault::NotHttps),
            ("ftp://cloud.example.org", UrlFault::NotHttps),
            (
                "https://user:secret@cloud.example.org",
                UrlFault::NotAnOrigin,
            ),
            ("https://cloud.example.org/app", UrlFault::NotAnOrigin),
            ("https://cloud.example.org/?a=1", UrlFault::NotAnOrigin),
            ("cloud.example.org", UrlFault::NotAnOrigin),
            ("", UrlFault::NotAnOrigin),
        ];

        for (url, fault) in cases {
            // Act
            let parsed = target(url);

            // Assert
            assert_eq!(parsed.map(|_| ()), Err(fault), "{url}");
        }
    }
}
