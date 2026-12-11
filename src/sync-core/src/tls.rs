//! The TLS client policy: TLS 1.3 only, ALPN `h2` only, certificates checked by the platform verifier.

use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::ring;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, DistinguishedName, SignatureScheme};
use rustls_platform_verifier::Verifier;

/// What the server showed in a handshake that the platform verifier accepted: a host asks its own trust store about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerCertificates {
    /// The name or address the certificate was checked for.
    pub host: String,
    /// DER, the server's own certificate first, then what it sent with it.
    pub chain: Vec<Vec<u8>>,
}

impl crate::HttpSyncClient {
    /// What the server showed in the latest TLS handshake that did not resume an earlier one; `None` over plain HTTP.
    pub fn server_certificates(&self) -> Option<ServerCertificates> {
        let shown = self.shown.lock();
        shown.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The certificates of the latest full handshake of one client.
pub(crate) type Shown = Arc<Mutex<Option<ServerCertificates>>>;

/// The platform verifier decides; what it accepted is kept in `shown`.
#[derive(Debug)]
struct KeepsShown {
    verifier: Verifier,
    shown: Shown,
}

impl ServerCertVerifier for KeepsShown {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let verified = self.verifier.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        )?;
        let chain = std::iter::once(end_entity).chain(intermediates);
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = Some(ServerCertificates {
            host: server_name.to_str().into_owned(),
            chain: chain.map(|certificate| certificate.to_vec()).collect(),
        });
        Ok(verified)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.verifier.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.verifier.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.verifier.supported_verify_schemes()
    }

    fn root_hint_subjects(&self) -> Option<&[DistinguishedName]> {
        self.verifier.root_hint_subjects()
    }
}

/// `extra_roots` are trusted in addition to the system store; the release path passes none.
pub(crate) fn client_config(
    extra_roots: Vec<CertificateDer<'static>>,
    shown: Shown,
) -> Result<ClientConfig, rustls::Error> {
    let provider = Arc::new(ring::default_provider());
    let verifier = verifier(extra_roots, Arc::clone(&provider))?;
    // `dangerous()` is rustls's name for installing any verifier; the platform verifier is the one that decides.
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(KeepsShown { verifier, shown }))
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec()];
    Ok(config)
}

#[cfg(not(target_os = "android"))]
fn verifier(
    extra_roots: Vec<CertificateDer<'static>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
) -> Result<Verifier, rustls::Error> {
    Verifier::new_with_extra_roots(extra_roots, provider)
}

/// The Android verifier takes no extra roots; only the test entry point passes any, and it is not built there.
#[cfg(target_os = "android")]
fn verifier(
    _extra_roots: Vec<CertificateDer<'static>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
) -> Result<Verifier, rustls::Error> {
    Verifier::new(provider)
}
