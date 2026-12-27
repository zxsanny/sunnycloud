//! A local stand-in for the operator's reverse proxy: a TLS listener on loopback with a certificate for
//! `localhost` from a CA generated per run, the TLS versions and ALPN protocols a test chooses, and behind it
//! either the real API (bytes copied to its h2c listener) or a fixed HTTP/2 answer that records each request.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http2;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioExecutor, TokioIo};
use rcgen::{CertificateParams, Issuer, KeyPair, SanType};
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, SupportedProtocolVersion};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

pub const TLS13: &[&SupportedProtocolVersion] = &[&rustls::version::TLS13];
pub const TLS12: &[&SupportedProtocolVersion] = &[&rustls::version::TLS12];
pub const H2: &[&[u8]] = &[b"h2"];
pub const HTTP1: &[&[u8]] = &[b"http/1.1"];

/// What sits behind the TLS listener.
#[derive(Clone, Copy)]
pub enum Backend {
    /// The real API's public listener (HTTP/1.1 and h2c prior knowledge).
    Api(SocketAddr),
    /// An HTTP/2 server that answers this status with an HTML body without reading the request body, as nginx
    /// does on its body limit.
    Answer(u16),
}

/// One request the `Answer` backend saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub content_length: Option<String>,
    pub credentials: bool,
}

pub struct Proxy {
    pub port: u16,
    pub ca: CertificateDer<'static>,
    pub seen: Arc<Mutex<Vec<Seen>>>,
    task: JoinHandle<()>,
}

impl Proxy {
    pub async fn start(
        versions: &'static [&'static SupportedProtocolVersion],
        alpn: &[&[u8]],
        backend: Backend,
    ) -> Proxy {
        let (ca, config) = certificates(versions, alpn);
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("proxy binds");
        let port = listener.local_addr().expect("proxy address").port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let task = tokio::spawn({
            let seen = Arc::clone(&seen);
            async move {
                while let Ok((client, _)) = listener.accept().await {
                    tokio::spawn(serve(acceptor.clone(), client, backend, Arc::clone(&seen)));
                }
            }
        });
        Proxy {
            port,
            ca,
            seen,
            task,
        }
    }

    /// The public URL of this proxy, by name, so the check resolves it.
    pub fn url(&self) -> String {
        format!("https://localhost:{}", self.port)
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().expect("seen lock").clone()
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(
    acceptor: TlsAcceptor,
    client: TcpStream,
    backend: Backend,
    seen: Arc<Mutex<Vec<Seen>>>,
) {
    // A failed handshake is part of some tests (a client that refuses TLS 1.2 would end here); it is printed
    // for the test log, and the test asserts on the client's side.
    let mut tls = match acceptor.accept(client).await {
        Ok(tls) => tls,
        Err(error) => {
            eprintln!("fixture proxy handshake ended: {error}");
            return;
        }
    };
    let ended = match backend {
        Backend::Api(upstream) => match TcpStream::connect(upstream).await {
            Ok(mut server) => tokio::io::copy_bidirectional(&mut tls, &mut server)
                .await
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        },
        Backend::Answer(status) => http2::Builder::new(TokioExecutor::new())
            .serve_connection(
                TokioIo::new(tls),
                service_fn(move |request| answer(request, status, Arc::clone(&seen))),
            )
            .await
            .map_err(|error| error.to_string()),
    };
    if let Err(error) = ended {
        eprintln!("fixture proxy connection ended: {error}");
    }
}

async fn answer(
    request: Request<Incoming>,
    status: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
) -> Result<Response<Full<Bytes>>, hyper::http::Error> {
    let headers = request.headers();
    seen.lock().expect("seen lock").push(Seen {
        method: request.method().to_string(),
        path: request.uri().path().to_owned(),
        content_length: headers
            .get("content-length")
            .map(|value| value.to_str().expect("length text").to_owned()),
        credentials: headers.contains_key("authorization") || headers.contains_key("cookie"),
    });
    Response::builder()
        .status(status)
        .header("content-type", "text/html")
        .body(Full::new(Bytes::from_static(
            b"<html><body>413 Request Entity Too Large</body></html>",
        )))
}

fn certificates(
    versions: &'static [&'static SupportedProtocolVersion],
    alpn: &[&[u8]],
) -> (CertificateDer<'static>, ServerConfig) {
    let ca_key = KeyPair::generate().expect("CA key");
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).expect("CA params");
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let ca = ca_params.self_signed(&ca_key).expect("CA certificate");
    let issuer = Issuer::from_params(&ca_params, &ca_key);
    let leaf_key = KeyPair::generate().expect("leaf key");
    let mut leaf_params =
        CertificateParams::new(vec!["localhost".to_owned()]).expect("leaf params");
    leaf_params
        .subject_alt_names
        .push(SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    leaf_params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let leaf = leaf_params
        .signed_by(&leaf_key, &issuer)
        .expect("leaf certificate");
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    let mut config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_protocol_versions(versions)
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(vec![leaf.der().clone()], key)
        .expect("leaf chain");
    config.alpn_protocols = alpn.iter().map(|name| name.to_vec()).collect();
    (ca.der().clone(), config)
}
