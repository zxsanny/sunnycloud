//! The Google Drive connection of a person (AZ-4722): Google's authorization with read-only access, the refresh token
//! kept sealed by 04, and a fresh access token for the import job (AZ-4723).

use std::fmt;

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::model::Principal;
use super::sign_in::{AuthorizationRedirect, BrowserBinding, CallbackParams};
use crate::common::Fault;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveConnectionState {
    Connected,
    /// Google refused the refresh token (`invalid_grant`): the person revoked the access, or the app's
    /// consent screen is still in Testing and the token ended after 7 days. Only a new connection helps.
    ReconnectNeeded,
}

/// A person's connection as a client may see it; the token never leaves 01.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveConnection {
    pub google_email: String,
    pub state: DriveConnectionState,
    pub connected_at: Timestamp,
}

/// A Google access token, valid for about an hour. `Debug` prints a placeholder.
pub struct DriveAccessToken(pub Zeroizing<String>);

impl fmt::Debug for DriveAccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DriveAccessToken(<redacted>)")
    }
}

#[derive(Debug, Error)]
pub enum DriveConnectionError {
    /// No OAuth client is configured (the secret files `google_drive_client_id`, `google_drive_client_secret`).
    #[error("google drive import is off")]
    FeatureOff,
    #[error("host mismatch")]
    HostMismatch,
    /// The state is unknown, expired, already used, or was begun by another session or browser.
    #[error("untrusted state")]
    UntrustedState,
    /// Google's callback carries an error (the person declined), or Google refused the code.
    #[error("authorization refused")]
    Refused,
    #[error("not connected")]
    NotConnected,
    #[error("reconnect needed")]
    ReconnectNeeded,
    #[error("google unavailable")]
    ProviderUnavailable,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Connect, read and disconnect, on behalf of the signed-in person (a browser session).
#[async_trait]
pub trait DriveConnectionService: Send + Sync {
    /// Google's authorization URL for the caller's session, and the browser binding the route sets as a cookie.
    async fn begin(
        &self,
        principal: &Principal,
    ) -> Result<AuthorizationRedirect, DriveConnectionError>;

    /// The callback: the state must have been begun by this session in this browser. Replaces an earlier connection.
    async fn complete(
        &self,
        principal: &Principal,
        callback_params: CallbackParams,
        browser_binding: &BrowserBinding,
        host: &str,
    ) -> Result<DriveConnection, DriveConnectionError>;

    /// `None` when the person has no connection.
    async fn status(
        &self,
        principal: &Principal,
    ) -> Result<Option<DriveConnection>, DriveConnectionError>;

    /// Removes the token, then asks Google to revoke it; a failed revoke is logged, never returned. Without a
    /// connection it is a success.
    async fn disconnect(&self, principal: &Principal) -> Result<(), DriveConnectionError>;
}

/// The access token the import job asks for before it calls Google (AZ-4723).
#[async_trait]
pub trait DriveAccess: Send + Sync {
    /// A fresh token from the sealed refresh token. `NotConnected` after a disconnect, so a running job stops;
    /// `ReconnectNeeded` once Google refused the refresh token.
    async fn access_token(
        &self,
        account_id: Uuid,
    ) -> Result<DriveAccessToken, DriveConnectionError>;
}

/// The account erase's part of the connection (AZ-4732): 07's purger asks 01, outside its claim transaction, to
/// end an erased person's grant at Google, so that no earlier database copy keeps a working token.
#[async_trait]
pub trait DriveGrantRevoker: Send + Sync {
    /// For an account in `deleting`: deletes its connection, then asks Google to revoke the token, best effort (a
    /// failed revoke is logged, never returned). Nothing for an account in any other state or without a
    /// connection, and nothing while the import is off. `Unexpected` only when the database fails.
    async fn revoke_for_erase(&self, account_id: Uuid) -> Result<(), DriveConnectionError>;
}
