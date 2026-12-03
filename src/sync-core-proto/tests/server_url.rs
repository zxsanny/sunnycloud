//! AC-3: plain HTTP refused (AC-54); open point 3 rules.

use sync_core_proto::{ServerUrl, UrlError};

#[test]
fn plain_http_is_refused_unless_the_caller_allows_it() {
    assert_eq!(
        ServerUrl::parse("http://sunnycloud.test", false),
        Err(UrlError::InsecureScheme)
    );
    let url = ServerUrl::parse("http://sunnycloud.test", true).expect("allowed");
    assert!(!url.is_https());
}

#[test]
fn https_is_accepted_and_normalised() {
    let url = ServerUrl::parse("HTTPS://SunnyCloud.Test:8443/prefix//", false).expect("https");

    assert!(url.is_https());
    assert_eq!(url.as_str(), "https://sunnycloud.test:8443/prefix");
    assert_eq!(
        ServerUrl::parse("https://sunnycloud.test/", false)
            .expect("https")
            .as_str(),
        "https://sunnycloud.test"
    );
    assert_eq!(
        ServerUrl::parse("https://[::1]:8080", false)
            .expect("ipv6")
            .as_str(),
        "https://[::1]:8080"
    );
}

#[test]
fn text_without_a_host_with_another_scheme_or_with_user_info_query_fragment_bad_port_or_whitespace_is_invalid()
 {
    // Arrange
    let groups: [(&str, &[&str]); 2] = [
        (
            "no host or another scheme",
            &[
                "",
                "sunnycloud.test",
                "https://",
                "https:///path",
                "https://:443",
                "ftp://sunnycloud.test",
                "ws://sunnycloud.test",
                "//sunnycloud.test",
                "https:sunnycloud.test",
                "file:///etc/passwd",
            ],
        ),
        (
            "user info, query, fragment, bad port or whitespace",
            &[
                "https://user@sunnycloud.test",
                "https://user:pw@sunnycloud.test",
                "https://sunnycloud.test?x=1",
                "https://sunnycloud.test/path?x=1",
                "https://sunnycloud.test#frag",
                "https://sunnycloud.test:0",
                "https://sunnycloud.test:65536",
                "https://sunnycloud.test:abc",
                "https://sunnycloud.test:",
                "https://sunny cloud.test",
                "https://sunnycloud.test/\n",
                "https://sun_nycloud.test",
                "https://[]",
                "https://[zz::1]",
            ],
        ),
    ];

    for (group, texts) in groups {
        for text in texts {
            // Act
            let parsed = ServerUrl::parse(text, true);

            // Assert
            assert_eq!(parsed, Err(UrlError::Invalid), "case {group}: {text:?}");
        }
    }
}

#[test]
fn an_invalid_http_url_is_invalid_not_insecure() {
    assert_eq!(ServerUrl::parse("http://", false), Err(UrlError::Invalid));
    assert_eq!(
        ServerUrl::parse("http://user@h.test", false),
        Err(UrlError::Invalid)
    );
}
