//! The TLS client policy: TLS 1.3 only, ALPN `h2` only, certificates checked by the platform verifier.

use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::aws_lc_rs;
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
    let provider = Arc::new(aws_lc_rs::default_provider());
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

#[cfg(test)]
mod tests {
    use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
    use rustls::crypto::{CryptoProvider, SupportedKxGroup, aws_lc_rs::kx_group};
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    use rustls::{ClientConnection, HandshakeKind, NamedGroup, ServerConfig, ServerConnection};

    use super::*;

    /// The group and the kind of a handshake of this client with a server that has only `groups`.
    fn handshake(groups: Vec<&'static dyn SupportedKxGroup>) -> (NamedGroup, HandshakeKind) {
        let ca_key = KeyPair::generate().expect("CA key");
        let mut ca_params = CertificateParams::new(Vec::<String>::new()).expect("CA params");
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca = ca_params.self_signed(&ca_key).expect("CA certificate");
        let issuer = Issuer::from_params(&ca_params, &ca_key);
        let key = KeyPair::generate().expect("server key");
        let leaf = CertificateParams::new(vec!["localhost".to_owned()])
            .expect("server params")
            .signed_by(&key, &issuer)
            .expect("server certificate");
        let provider = CryptoProvider {
            kx_groups: groups,
            ..aws_lc_rs::default_provider()
        };
        let mut server = ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("server versions")
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.der().clone()],
                PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .expect("server chain");
        server.alpn_protocols = vec![b"h2".to_vec()];

        let client = client_config(vec![ca.der().clone()], Shown::default()).expect("client");
        let name = ServerName::try_from("localhost").expect("name");
        let mut client = ClientConnection::new(Arc::new(client), name).expect("client side");
        let mut server = ServerConnection::new(Arc::new(server)).expect("server side");
        while client.is_handshaking() || server.is_handshaking() {
            let mut wire = Vec::new();
            client.write_tls(&mut wire).expect("client writes");
            server.read_tls(&mut wire.as_slice()).expect("server reads");
            server.process_new_packets().expect("server accepts");
            let mut wire = Vec::new();
            server.write_tls(&mut wire).expect("server writes");
            client.read_tls(&mut wire.as_slice()).expect("client reads");
            client.process_new_packets().expect("client accepts");
        }
        let group = client.negotiated_key_exchange_group().expect("a group");
        (group.name(), client.handshake_kind().expect("a kind"))
    }

    #[test]
    fn the_key_exchange_is_post_quantum_where_the_server_has_it() {
        // Arrange, act
        let (group, kind) = handshake(vec![kx_group::X25519, kx_group::X25519MLKEM768]);
        // Assert: in the first message, without a second round trip
        assert_eq!(group, NamedGroup::X25519MLKEM768);
        assert_eq!(kind, HandshakeKind::Full);
    }

    #[test]
    fn a_server_without_post_quantum_groups_still_gets_x25519() {
        // Arrange, act
        let (group, _) = handshake(vec![kx_group::X25519]);
        // Assert
        assert_eq!(group, NamedGroup::X25519);
    }
}
