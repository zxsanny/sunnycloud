//! The Google Drive connection of a person (AZ-4722): [`IdentityDriveConnections`] is the
//! `DriveConnectionService` of 11's routes and the `DriveAccess` of 03's import job (AZ-4723).
//!
//! `begin` stores a one-time state bound to the browser, the account and the session; the callback consumes it,
//! redeems the code with Google and keeps the refresh token sealed by 04's master key. The token never leaves this
//! crate: the job gets a fresh access token, valid about an hour. Google refusing the refresh token
//! (`invalid_grant`) marks the connection "reconnect needed"; disconnecting deletes the row, then revokes the token
//! at Google, best effort. Connecting and disconnecting write their mandatory audit event with the row (AZ-4732);
//! an account erase deletes the row and revokes the token the same way, without an event of its own
//! ([`DriveGrantRevoker`]).

use std::future::Future;
use std::str;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    AuthorizationRedirect, BlobError, BrowserBinding, CallbackParams, DriveAccess,
    DriveAccessToken, DriveConnection, DriveConnectionError, DriveConnectionService,
    DriveConnectionState, DriveGrantRevoker, Fault, Principal, SealedSecret, SecretSealer,
    async_trait,
};
use sc_audit::AuditWriter;
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_ids::{TokenHash, new_random_text, sha256_token};
use sc_observability::{log_error, log_info, log_warn};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::audit_events;
use crate::auth_repo::{self, NewState};
use crate::config::IdentityConfig;
use crate::drive_repo::{self, NewConnection, StoredConnection};
use crate::error::IdentityError;
use crate::outbound::OutboundClient;
use crate::provider::{
    AuthorizationRequest, CodeExchange, GoogleDriveClient, ProviderError, RefreshError,
};
use crate::sign_in::PublicUrl;

/// The `provider` of the import's rows in `oauth_states`; no sign-in provider can have this key.
const STATE_PROVIDER: &str = "google_drive";
/// The page the callback sends the browser back to.
const RETURN_TO: &str = "/imports/google-drive";

pub struct IdentityDriveConnections {
    db: Db,
    clock: Arc<dyn Clock>,
    sealer: Arc<dyn SecretSealer>,
    audit: AuditWriter,
    /// `None` while the import is off: every operation answers `FeatureOff`.
    client: Option<GoogleDriveClient>,
    public_url: PublicUrl,
    oauth_state_ttl: Duration,
    provider_timeout: Duration,
}

impl IdentityDriveConnections {
    /// Builds the Google client when both client files are set. Opens no connection.
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        config: &IdentityConfig,
        sealer: Arc<dyn SecretSealer>,
        audit: AuditWriter,
    ) -> Result<Self, IdentityError> {
        let public_url = PublicUrl::of(config)?;
        let client = match &config.google_drive {
            Some(drive) => {
                let http = OutboundClient::new(config.allow_plain_http_dev)
                    .map_err(|error| IdentityError::OutboundSetup(Box::new(error)))?;
                Some(GoogleDriveClient::new(
                    drive,
                    Arc::new(http),
                    Arc::clone(&clock),
                )?)
            }
            None => None,
        };
        Ok(IdentityDriveConnections {
            db,
            clock,
            sealer,
            audit,
            client,
            public_url,
            oauth_state_ttl: config.oauth_state_ttl,
            provider_timeout: config.provider_timeout,
        })
    }

    fn client(&self) -> Result<&GoogleDriveClient, DriveConnectionError> {
        self.client.as_ref().ok_or(DriveConnectionError::FeatureOff)
    }

    /// One Google call under `provider_timeout`; a failure is logged by its class only.
    async fn bounded<T>(
        &self,
        call: &'static str,
        exchange: impl Future<Output = Result<T, ProviderError>>,
    ) -> Result<T, DriveConnectionError> {
        let (error, class) = match tokio::time::timeout(self.provider_timeout, exchange).await {
            Ok(Ok(value)) => return Ok(value),
            Ok(Err(ProviderError::Rejected(_))) => (DriveConnectionError::Refused, "rejected"),
            Ok(Err(ProviderError::Unavailable(_))) | Err(_) => {
                (DriveConnectionError::ProviderUnavailable, "unavailable")
            }
        };
        log_warn!("google drive call failed", kind = call, err_code = class);
        Err(error)
    }

    async fn store(
        &self,
        principal: &Principal,
        email: &str,
        refresh_token: &str,
    ) -> Result<Timestamp, DriveConnectionError> {
        let account = principal.account_id;
        let sealed = self
            .sealer
            .seal(&token_aad(account), refresh_token.as_bytes())
            .map_err(unexpected)?;
        let connected_at = self.clock.now_utc();
        drive_repo::upsert(
            &self.db,
            &self.audit,
            NewConnection {
                account_id: account,
                google_email: email,
                sealed_refresh_token: &sealed.bytes,
                master_key_id: sealed.master_key_id,
                connected_at,
            },
            audit_events::google_drive_connected(principal),
        )
        .await
        .map_err(unexpected)?;
        Ok(connected_at)
    }

    /// The refresh token of `row`; `None` when it no longer opens (its master key was retired).
    fn open(
        &self,
        account: Uuid,
        sealed: &SealedSecret,
    ) -> Result<Option<Zeroizing<String>>, DriveConnectionError> {
        let plaintext = match self.sealer.open(&token_aad(account), sealed) {
            Ok(plaintext) => plaintext,
            Err(BlobError::KeyUnavailable) => return Ok(None),
            Err(other) => return Err(unexpected(other)),
        };
        let text = str::from_utf8(&plaintext).map_err(unexpected)?;
        Ok(Some(Zeroizing::new(text.to_owned())))
    }

    /// Stores a token Google rotated; a failure keeps the previous one, which Google still accepts.
    async fn keep_rotated(&self, account: Uuid, previous: &[u8], rotated: &str) {
        let sealed = match self.sealer.seal(&token_aad(account), rotated.as_bytes()) {
            Ok(sealed) => sealed,
            Err(error) => {
                log_error!(
                    "google drive rotated refresh token not sealed",
                    account_id = account,
                    err = &error
                );
                return;
            }
        };
        let replaced = drive_repo::replace_token(
            &self.db,
            account,
            previous,
            &sealed.bytes,
            sealed.master_key_id,
        )
        .await;
        if let Err(error) = replaced {
            log_error!(
                "google drive rotated refresh token not stored",
                account_id = account,
                err = &error
            );
        }
    }
}

#[async_trait]
impl DriveConnectionService for IdentityDriveConnections {
    async fn begin(
        &self,
        principal: &Principal,
    ) -> Result<AuthorizationRedirect, DriveConnectionError> {
        let client = self.client()?;
        let (state, nonce, pkce_verifier, binding) = (random()?, random()?, random()?, random()?);
        let redirect_uri = self.public_url.drive_callback_url();
        let url = self
            .bounded(
                "authorize",
                client.authorization_url(&AuthorizationRequest {
                    redirect_uri: &redirect_uri,
                    state: &state,
                    nonce: &nonce,
                    pkce_verifier: &pkce_verifier,
                }),
            )
            .await?;
        let created_at = self.clock.now_utc();
        let expires_at = created_at
            .checked_add(self.oauth_state_ttl)
            .ok_or_else(|| unexpected(IdentityError::TimeOutOfRange))?;
        auth_repo::insert_state(
            &self.db,
            NewState {
                state_hash: &bound_state_hash(&state, &binding, principal),
                provider: STATE_PROVIDER,
                nonce: &nonce,
                pkce_verifier: &pkce_verifier,
                return_to: RETURN_TO,
                client_kind: "web",
                invite_token_hash: None,
                code_challenge: None,
                created_at,
                expires_at,
            },
        )
        .await
        .map_err(unexpected)?;
        Ok(AuthorizationRedirect {
            url,
            browser_binding: BrowserBinding(binding),
        })
    }

    async fn complete(
        &self,
        principal: &Principal,
        callback_params: CallbackParams,
        browser_binding: &BrowserBinding,
        host: &str,
    ) -> Result<DriveConnection, DriveConnectionError> {
        let client = self.client()?;
        if !self.public_url.matches_host(host) {
            return Err(DriveConnectionError::HostMismatch);
        }
        let state = param(&callback_params, "state").ok_or(DriveConnectionError::UntrustedState)?;
        let hash = bound_state_hash(state, &browser_binding.0, principal);
        let stored = auth_repo::consume_state(&self.db, &hash)
            .await
            .map_err(unexpected)?;
        let now = self.clock.now_utc().as_unix_micros();
        let Some(stored) =
            stored.filter(|row| row.provider == STATE_PROVIDER && row.expires_at_micros > now)
        else {
            return Err(DriveConnectionError::UntrustedState);
        };
        if param(&callback_params, "error").is_some() {
            return Err(DriveConnectionError::Refused);
        }
        let code = param(&callback_params, "code").ok_or(DriveConnectionError::Refused)?;
        let redirect_uri = self.public_url.drive_callback_url();
        let grant = self
            .bounded(
                "exchange",
                client.exchange(&CodeExchange {
                    code,
                    redirect_uri: &redirect_uri,
                    nonce: &stored.nonce,
                    pkce_verifier: &stored.pkce_verifier,
                }),
            )
            .await?;
        let connected_at = self
            .store(principal, &grant.email, &grant.refresh_token)
            .await?;
        log_info!("google drive connected", account_id = principal.account_id);
        Ok(DriveConnection {
            google_email: grant.email,
            state: DriveConnectionState::Connected,
            connected_at,
        })
    }

    async fn status(
        &self,
        principal: &Principal,
    ) -> Result<Option<DriveConnection>, DriveConnectionError> {
        self.client()?;
        let row = drive_repo::find(&self.db, principal.account_id)
            .await
            .map_err(unexpected)?;
        Ok(row.map(connection))
    }

    async fn disconnect(&self, principal: &Principal) -> Result<(), DriveConnectionError> {
        let client = self.client()?;
        let account = principal.account_id;
        let event = audit_events::google_drive_disconnected(principal);
        let Some((bytes, master_key_id)) =
            drive_repo::delete(&self.db, &self.audit, account, event)
                .await
                .map_err(unexpected)?
        else {
            return Ok(());
        };
        log_info!("google drive disconnected", account_id = account);
        self.revoke_deleted(client, account, bytes, master_key_id)
            .await;
        Ok(())
    }
}

#[async_trait]
impl DriveGrantRevoker for IdentityDriveConnections {
    async fn revoke_for_erase(&self, account_id: Uuid) -> Result<(), DriveConnectionError> {
        let Some(client) = self.client.as_ref() else {
            return Ok(());
        };
        let Some((bytes, master_key_id)) = drive_repo::delete_if_deleting(&self.db, account_id)
            .await
            .map_err(unexpected)?
        else {
            return Ok(());
        };
        log_info!(
            "google drive connection of an erased account deleted",
            account_id = account_id
        );
        self.revoke_deleted(client, account_id, bytes, master_key_id)
            .await;
        Ok(())
    }
}

impl IdentityDriveConnections {
    /// Asks Google to revoke the token of a connection just deleted; a failure is logged at WARN, never returned.
    async fn revoke_deleted(
        &self,
        client: &GoogleDriveClient,
        account: Uuid,
        bytes: Vec<u8>,
        master_key_id: i16,
    ) {
        let sealed = SealedSecret {
            bytes,
            master_key_id,
        };
        match self.open(account, &sealed) {
            Ok(Some(refresh_token)) => {
                if self
                    .bounded("revoke", client.revoke(&refresh_token))
                    .await
                    .is_err()
                {
                    log_warn!(
                        "google drive token deleted but not revoked",
                        account_id = account
                    );
                }
            }
            Ok(None) => log_warn!(
                "google drive token deleted but not revoked: its master key is not held",
                account_id = account
            ),
            Err(error) => log_warn!(
                "google drive token deleted but not revoked",
                account_id = account,
                err = &error
            ),
        }
    }
}

#[async_trait]
impl DriveAccess for IdentityDriveConnections {
    async fn access_token(
        &self,
        account_id: Uuid,
    ) -> Result<DriveAccessToken, DriveConnectionError> {
        let client = self.client()?;
        let row = drive_repo::find(&self.db, account_id)
            .await
            .map_err(unexpected)?
            .ok_or(DriveConnectionError::NotConnected)?;
        if row.reconnect_needed {
            return Err(DriveConnectionError::ReconnectNeeded);
        }
        let sealed = SealedSecret {
            bytes: row.sealed_refresh_token,
            master_key_id: row.master_key_id,
        };
        let Some(refresh_token) = self.open(account_id, &sealed)? else {
            return Err(DriveConnectionError::ReconnectNeeded);
        };
        match tokio::time::timeout(self.provider_timeout, client.refresh(&refresh_token)).await {
            Ok(Ok(tokens)) => {
                if let Some(rotated) = &tokens.refresh_token {
                    self.keep_rotated(account_id, &sealed.bytes, rotated).await;
                }
                Ok(DriveAccessToken(tokens.access_token))
            }
            Ok(Err(RefreshError::InvalidGrant)) => {
                drive_repo::mark_reconnect_needed(&self.db, account_id, &sealed.bytes)
                    .await
                    .map_err(unexpected)?;
                log_warn!(
                    "google drive refresh token refused: reconnect needed",
                    account_id = account_id
                );
                Err(DriveConnectionError::ReconnectNeeded)
            }
            Ok(Err(RefreshError::Provider(_))) | Err(_) => {
                log_warn!(
                    "google drive call failed",
                    kind = "refresh",
                    err_code = "unavailable"
                );
                Err(DriveConnectionError::ProviderUnavailable)
            }
        }
    }
}

/// Bound to the browser, the account and the session that began it: a callback in another browser, under another
/// account or under another session of the same person finds no state, and no sign-in state hashes the same way.
fn bound_state_hash(state: &str, browser_binding: &str, principal: &Principal) -> TokenHash {
    sha256_token(format!(
        "{state}{browser_binding}|google-drive|{}|{}",
        principal.account_id, principal.session_or_device_id
    ))
}

/// The AAD of a sealed refresh token: it opens only for its own account.
fn token_aad(account: Uuid) -> Vec<u8> {
    [
        b"google-drive-refresh-token|".as_slice(),
        account.as_bytes(),
    ]
    .concat()
}

fn connection(row: StoredConnection) -> DriveConnection {
    DriveConnection {
        google_email: row.google_email,
        state: if row.reconnect_needed {
            DriveConnectionState::ReconnectNeeded
        } else {
            DriveConnectionState::Connected
        },
        connected_at: row.connected_at,
    }
}

fn param<'a>(params: &'a CallbackParams, name: &str) -> Option<&'a str> {
    params
        .0
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn random() -> Result<String, DriveConnectionError> {
    new_random_text().map_err(unexpected)
}

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> DriveConnectionError {
    DriveConnectionError::Unexpected(Fault::from(error))
}
