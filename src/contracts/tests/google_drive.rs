//! AZ-4722: the Google access token never prints.

use contracts::DriveAccessToken;
use zeroize::Zeroizing;

const ACCESS: &str = "ya29.access-secret-KKKK1111";

#[test]
fn drive_access_token_debug_prints_a_placeholder() {
    // Arrange
    let token = DriveAccessToken(Zeroizing::new(ACCESS.to_owned()));

    // Act
    let printed = format!("{token:?}");

    // Assert
    assert_eq!(printed, "DriveAccessToken(<redacted>)");
}
