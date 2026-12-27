//! The one way 21 builds an outbound HTTPS client (the check-in, the link to the main server): rustls with the ring
//! provider and the platform's trust store, as 01's outbound client; HTTP/1.1, no redirect, no proxy. Plain HTTP is
//! taken for a loopback host only (tests and a private path on the same machine).

use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, Url, redirect};
use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs;
use rustls_platform_verifier::Verifier;

#[derive(Debug, thiserror::Error)]
pub enum AddressError {
    #[error("not an https address")]
    Invalid,
    #[error("plain http is taken for a loopback host only")]
    PlainHttp,
    #[error("the https client could not be built")]
    Client(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// How long a call may take: `total` bounds the whole call (none for streamed bodies), `read` each read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub connect: Duration,
    pub read: Duration,
    pub total: Option<Duration>,
}

/// `address` parsed and checked: https, or http to a loopback host.
pub(crate) fn checked(address: &str) -> Result<Url, AddressError> {
    let url = Url::parse(address).map_err(|_| AddressError::Invalid)?;
    let host = url.host_str().ok_or(AddressError::Invalid)?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let loopback = bare == "localhost"
        || bare
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    match url.scheme() {
        "https" => Ok(url),
        "http" if loopback => Ok(url),
        "http" => Err(AddressError::PlainHttp),
        _ => Err(AddressError::Invalid),
    }
}

pub(crate) fn client(limits: Limits) -> Result<Client, AddressError> {
    build(limits).map_err(AddressError::Client)
}

fn build(limits: Limits) -> Result<Client, Box<dyn std::error::Error + Send + Sync>> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = Verifier::new(Arc::clone(&provider))?;
    // `dangerous()` is rustls's name for installing any verifier; this one is the platform verifier.
    let mut tls = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    let mut builder = Client::builder()
        .tls_backend_preconfigured(tls)
        .http1_only()
        .redirect(redirect::Policy::none())
        .no_proxy()
        .connect_timeout(limits.connect)
        .read_timeout(limits.read);
    if let Some(total) = limits.total {
        builder = builder.timeout(total);
    }
    Ok(builder.build()?)
}
