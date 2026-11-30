//! The doctor checks 11 owns (AZ-4023, 12 section 6): the public URL check and the proxy check. Both go to the
//! public URL through the operator's reverse proxy, never to the API's own listener, so they measure what the
//! proxy does; both are read-only and print no secret.

mod connect;
mod proxy;
mod public_url;

pub use connect::{ProbeTls, ProbeTlsError};
pub use proxy::ProxyCheck;
pub use public_url::PublicUrlCheck;

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use contracts::{DoctorCheck, DoctorContext, FindingLevel};
    use rustls::pki_types::CertificateDer;

    use super::*;

    #[tokio::test]
    async fn without_a_trusted_ca_the_public_url_fails_naming_the_trust_store_and_the_probe_is_not_sent()
     {
        // Arrange
        let tls = ProbeTls::new(vec![CertificateDer::from(vec![1, 2, 3])]);
        let url = "https://localhost:1";
        let timeout = Duration::from_secs(1);
        let public_url = PublicUrlCheck::new(url, tls.clone(), timeout);
        let proxy = ProxyCheck::new(url, &["10.0.0.0/8".to_owned()], tls, timeout);

        // Act
        let url_found = public_url.run(&DoctorContext::default()).await;
        let proxy_found = proxy.run(&DoctorContext::default()).await;

        // Assert
        assert_eq!(url_found.len(), 1, "{url_found:?}");
        assert_eq!(url_found[0].level, FindingLevel::Fail);
        assert!(
            url_found[0].message.contains("trusts no CA"),
            "{}",
            url_found[0].message
        );
        assert!(url_found[0].remedy.contains("SSL_CERT_DIR"));
        assert_eq!(proxy_found[1].level, FindingLevel::Warn, "{proxy_found:?}");
        assert!(
            proxy_found[1]
                .message
                .contains("could not be sent: the api container trusts no CA")
        );
    }
}
