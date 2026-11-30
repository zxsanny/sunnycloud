//! AZ-4023: the public URL and proxy doctor checks against local stand-ins for the operator's reverse proxy:
//! real name resolution, real TLS handshakes and a real 3 MiB HTTP/2 probe, never a stub of the checks.

mod fixture;

use std::time::Duration;

use contracts::{DoctorCheck, DoctorContext, Finding, FindingLevel};
use sunnycloud_http_api::{ProbeTls, ProxyCheck, PublicUrlCheck};

use crate::harness::{Server, default_config};
use fixture::{Backend, H2, HTTP1, Proxy, TLS12, TLS13};

/// Short: the fixtures answer at once; a real install uses 10 s.
const TIMEOUT: Duration = Duration::from_secs(5);
const PROBE_BYTES: &str = "3145728";
const TRUSTED: &[&str] = &["172.18.0.0/16"];

fn tls(proxy: &Proxy) -> ProbeTls {
    ProbeTls::new(vec![proxy.ca.clone()])
}

fn trusted() -> Vec<String> {
    TRUSTED.iter().map(|range| (*range).to_owned()).collect()
}

async fn run(check: &dyn DoctorCheck) -> Vec<Finding> {
    check.run(&DoctorContext::default()).await
}

fn levels(found: &[Finding]) -> Vec<FindingLevel> {
    found.iter().map(|item| item.level).collect()
}

#[tokio::test]
async fn through_a_tls_1_3_h2_proxy_to_the_api_both_checks_are_ok_and_the_probe_changes_nothing() {
    // Arrange
    let api = Server::start(default_config()).await;
    let proxy = Proxy::start(TLS13, H2, Backend::Api(api.public)).await;
    let public_url = PublicUrlCheck::new(proxy.url(), tls(&proxy), TIMEOUT);
    let probe = ProxyCheck::new(proxy.url(), &trusted(), tls(&proxy), TIMEOUT);

    // Act
    let url_found = run(&public_url).await;
    let mut proxy_runs = Vec::new();
    for _ in 0..3 {
        proxy_runs.push(run(&probe).await);
    }

    // Assert
    assert_eq!(levels(&url_found), [FindingLevel::Ok], "{url_found:?}");
    for found in &proxy_runs {
        assert_eq!(
            levels(found),
            [FindingLevel::Ok, FindingLevel::Ok],
            "{found:?}"
        );
        assert!(
            found[1].message.contains("answered 401"),
            "{}",
            found[1].message
        );
    }
    assert_eq!(api.script.state_changes(), 0);
    assert!(api.script.log().is_empty(), "{:?}", api.script.log());
    api.stop().await.expect("the API stops");
}

#[tokio::test]
async fn a_plain_http_public_url_fails_naming_https() {
    // Arrange
    let check = PublicUrlCheck::new("http://localhost:8080", ProbeTls::new(Vec::new()), TIMEOUT);

    // Act
    let found = run(&check).await;

    // Assert
    assert_eq!(levels(&found), [FindingLevel::Fail]);
    assert!(
        found[0].message.contains("not https"),
        "{}",
        found[0].message
    );
    assert!(found[0].remedy.contains("public_url"));
}

#[tokio::test]
async fn a_name_that_does_not_resolve_fails_naming_name_resolution() {
    // Arrange
    let check = PublicUrlCheck::new(
        "https://sunnycloud-doctor.invalid",
        ProbeTls::new(Vec::new()),
        TIMEOUT,
    );

    // Act
    let found = run(&check).await;

    // Assert
    assert_eq!(levels(&found), [FindingLevel::Fail], "{found:?}");
    assert!(
        found[0].message.contains("name resolution"),
        "{}",
        found[0].message
    );
    assert!(found[0].remedy.contains("DNS"));
}

#[tokio::test]
async fn a_proxy_that_stops_at_tls_1_2_fails_naming_the_tls_version() {
    // Arrange
    let proxy = Proxy::start(TLS12, H2, Backend::Answer(401)).await;
    let check = PublicUrlCheck::new(proxy.url(), tls(&proxy), TIMEOUT);

    // Act
    let found = run(&check).await;

    // Assert
    assert_eq!(levels(&found), [FindingLevel::Fail], "{found:?}");
    assert!(
        found[0].message.contains("TLS 1.2, not TLS 1.3"),
        "{}",
        found[0].message
    );
    assert!(found[0].remedy.contains("TLS 1.3"));
}

#[tokio::test]
async fn a_proxy_without_http2_fails_the_public_url_and_the_probe_is_not_sent() {
    // Arrange
    let proxy = Proxy::start(TLS13, HTTP1, Backend::Answer(401)).await;
    let public_url = PublicUrlCheck::new(proxy.url(), tls(&proxy), TIMEOUT);
    let probe = ProxyCheck::new(proxy.url(), &trusted(), tls(&proxy), TIMEOUT);

    // Act
    let url_found = run(&public_url).await;
    let proxy_found = run(&probe).await;

    // Assert
    assert_eq!(levels(&url_found), [FindingLevel::Fail], "{url_found:?}");
    assert!(url_found[0].message.contains("HTTP/2"));
    assert!(url_found[0].remedy.contains("HTTP/2"));
    assert_eq!(proxy_found[1].level, FindingLevel::Warn, "{proxy_found:?}");
    assert!(proxy.seen().is_empty());
}

#[tokio::test]
async fn a_proxy_with_a_1_mb_body_limit_fails_the_probe_naming_413_and_the_body_limit() {
    // Arrange
    let proxy = Proxy::start(TLS13, H2, Backend::Answer(413)).await;
    let check = ProxyCheck::new(proxy.url(), &trusted(), tls(&proxy), TIMEOUT);

    // Act
    let found = run(&check).await;

    // Assert
    assert_eq!(
        levels(&found),
        [FindingLevel::Ok, FindingLevel::Fail],
        "{found:?}"
    );
    assert!(found[1].message.contains("413"));
    assert!(found[1].remedy.contains("body limit"));
    let seen = proxy.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(
        (
            seen[0].method.as_str(),
            seen[0].path.as_str(),
            seen[0].content_length.as_deref()
        ),
        ("POST", "/api/v1/commits", Some(PROBE_BYTES))
    );
    assert!(!seen[0].credentials, "the probe carries no credential");
}

#[tokio::test]
async fn an_empty_trusted_proxy_list_warns_that_all_clients_share_one_address() {
    // Arrange
    let proxy = Proxy::start(TLS13, H2, Backend::Answer(401)).await;
    let check = ProxyCheck::new(proxy.url(), &[], tls(&proxy), TIMEOUT);

    // Act
    let found = run(&check).await;

    // Assert
    assert_eq!(
        levels(&found),
        [FindingLevel::Warn, FindingLevel::Ok],
        "{found:?}"
    );
    assert!(found[0].message.contains("all clients share one address"));
}

#[tokio::test]
async fn a_secret_in_the_public_url_never_reaches_a_finding() {
    // Arrange
    let secret = "s3cr3t-password";
    let url = format!("https://operator:{secret}@localhost:1");
    let tls = ProbeTls::new(Vec::new());
    let public_url = PublicUrlCheck::new(url.clone(), tls.clone(), TIMEOUT);
    let probe = ProxyCheck::new(url, &trusted(), tls, TIMEOUT);

    // Act
    let mut found = run(&public_url).await;
    found.extend(run(&probe).await);

    // Assert
    assert!(
        found
            .iter()
            .all(|item| item.level != FindingLevel::Ok || item.message.contains("trusted"))
    );
    assert!(
        found
            .iter()
            .all(|item| !item.message.contains(secret) && !item.remedy.contains(secret)),
        "{found:?}"
    );
}
