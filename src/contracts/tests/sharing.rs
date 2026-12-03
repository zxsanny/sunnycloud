//! A share DTO that carries a token or a grant never prints it.

use contracts::{AccessGrant, CreatedShare};
use sc_clock::Timestamp;
use sc_ids::{RawToken, TokenKind};
use uuid::Uuid;

const NOW: Timestamp = Timestamp::from_unix_micros(1_793_956_272_123_456);
const SECRET: &str = "share-token-secret-AAAA1111";
const GRANT: &str = "grant-secret-BBBB2222";

#[test]
fn a_created_share_and_an_access_grant_print_placeholders() {
    // Arrange
    let created = CreatedShare {
        id: Uuid::from_u128(7),
        token: RawToken::from_presented(TokenKind::Share, SECRET.to_owned()),
        url_path: "/s/x".to_owned(),
        expires_at: NOW,
        has_password: false,
    };
    let grant = AccessGrant {
        value: GRANT.to_owned(),
        expires_at: NOW,
    };

    // Act
    let printed = format!("{created:?} {grant:?}");

    // Assert
    assert!(printed.contains("<redacted>"), "{printed}");
    assert!(!printed.contains(SECRET), "{printed}");
    assert!(!printed.contains(GRANT), "{printed}");
}
