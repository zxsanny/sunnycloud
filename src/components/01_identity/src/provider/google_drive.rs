//! The Google OAuth client of the Drive import (AZ-4722): Google's discovery, the authorization code with PKCE and
//! offline access for read-only Drive, the id token for the verified Google address, the refresh grant, and the
//! revocation. Built only while both client files are set.

use std::sync::Arc;

use oauth2::basic::BasicErrorResponseType;
use oauth2::http::{self, Method, header};
use oauth2::url::form_urlencoded;
use oauth2::{PkceCodeChallenge, RefreshToken};
use openidconnect::core::{CoreClient, CoreResponseType};
use openidconnect::{
    AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce,
    OAuth2TokenResponse, PkceCodeVerifier, RedirectUrl, RequestTokenError, Scope,
};
use sc_clock::Clock;
use sc_config::{KeyProblem, Reason};
use thiserror::Error;
use zeroize::Zeroizing;

use super::openid::{self, Discovered};
use super::{AuthorizationRequest, CodeExchange, ProviderError};
use crate::config::GoogleDriveConfig;
use crate::error::IdentityError;
use crate::outbound::OutboundClient;

/// The one Drive scope the import asks for: read every file, change none.
pub(crate) const DRIVE_READONLY_SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";

/// What a code exchange gives: the verified Google address and the refresh token.
pub(crate) struct DriveGrant {
    pub email: String,
    pub refresh_token: Zeroizing<String>,
}

/// What a refresh gives: an access token, and a new refresh token when Google rotates it.
pub(crate) struct DriveTokens {
    pub access_token: Zeroizing<String>,
    pub refresh_token: Option<Zeroizing<String>>,
}

#[derive(Debug, Error)]
pub(crate) enum RefreshError {
    /// Google answered `invalid_grant`: the refresh token is revoked or expired.
    #[error("refresh token refused")]
    InvalidGrant,
    #[error(transparent)]
    Provider(ProviderError),
}

#[derive(Debug, Error)]
#[error("{0}")]
struct Missing(&'static str);

#[derive(Debug, Error)]
#[error("revocation answered {0}")]
struct StatusError(http::StatusCode);

pub(crate) struct GoogleDriveClient {
    http: Arc<OutboundClient>,
    clock: Arc<dyn Clock>,
    issuer: IssuerUrl,
    client_id: ClientId,
    client_secret: ClientSecret,
    revocation_url: String,
}

fn rejected(error: impl std::error::Error + Send + Sync + 'static) -> ProviderError {
    ProviderError::Rejected(Box::new(error))
}

impl GoogleDriveClient {
    pub(crate) fn new(
        config: &GoogleDriveConfig,
        http: Arc<OutboundClient>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, IdentityError> {
        let issuer = IssuerUrl::new(config.issuer.clone()).map_err(|_| {
            IdentityError::Config(vec![KeyProblem::new(
                "google_drive_client_id",
                Reason::WrongType,
            )])
        })?;
        Ok(GoogleDriveClient {
            http,
            clock,
            issuer,
            client_id: ClientId::new(config.client_id.expose().clone()),
            client_secret: ClientSecret::new(config.client_secret.expose().clone()),
            revocation_url: config.revocation_url.clone(),
        })
    }

    async fn discover(&self, redirect_uri: Option<&str>) -> Result<Discovered, ProviderError> {
        let metadata = openid::discover(&self.http, &self.issuer).await?;
        let client = CoreClient::from_provider_metadata(
            metadata,
            self.client_id.clone(),
            Some(self.client_secret.clone()),
        );
        match redirect_uri {
            Some(uri) => Ok(client.set_redirect_uri(
                RedirectUrl::new(uri.to_owned())
                    .map_err(|error| ProviderError::Unavailable(Box::new(error)))?,
            )),
            None => Ok(client),
        }
    }

    /// Google's consent URL: read-only Drive and the address, offline access (a refresh token), consent asked
    /// every time (Google sends a refresh token only then), PKCE S256.
    pub(crate) async fn authorization_url(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<String, ProviderError> {
        let client = self.discover(Some(request.redirect_uri)).await?;
        let challenge = PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(
            request.pkce_verifier.to_owned(),
        ));
        let (state, nonce) = (request.state.to_owned(), request.nonce.to_owned());
        let (url, _, _) = client
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                move || CsrfToken::new(state),
                move || Nonce::new(nonce),
            )
            .add_scope(Scope::new("email".to_owned()))
            .add_scope(Scope::new(DRIVE_READONLY_SCOPE.to_owned()))
            .add_extra_param("access_type", "offline")
            .add_extra_param("prompt", "consent")
            .set_pkce_challenge(challenge)
            .url();
        Ok(url.into())
    }

    /// Redeems the callback code. Refused without a verified address, without a refresh token, and when the person
    /// unticked the Drive permission on Google's consent screen.
    pub(crate) async fn exchange(
        &self,
        exchange: &CodeExchange<'_>,
    ) -> Result<DriveGrant, ProviderError> {
        let client = self.discover(Some(exchange.redirect_uri)).await?;
        let token = client
            .exchange_code(AuthorizationCode::new(exchange.code.to_owned()))
            .map_err(rejected)?
            .set_pkce_verifier(PkceCodeVerifier::new(exchange.pkce_verifier.to_owned()))
            .request_async(&*self.http)
            .await
            .map_err(|error| match error {
                RequestTokenError::Request(transport) => openid::transport_error(transport),
                other => rejected(other),
            })?;
        let identity =
            openid::validated_identity(&client, &token, exchange.nonce, self.clock.as_ref(), true)?;
        let granted = token.scopes().is_none_or(|scopes| {
            scopes
                .iter()
                .any(|scope| scope.as_str() == DRIVE_READONLY_SCOPE)
        });
        if !granted {
            return Err(rejected(Missing(
                "the drive.readonly scope was not granted",
            )));
        }
        let email = identity
            .email
            .ok_or_else(|| rejected(Missing("no verified email")))?;
        let refresh_token = token
            .refresh_token()
            .ok_or_else(|| rejected(Missing("no refresh token")))?;
        Ok(DriveGrant {
            email,
            refresh_token: Zeroizing::new(refresh_token.secret().clone()),
        })
    }

    /// A fresh access token from the refresh token.
    pub(crate) async fn refresh(&self, refresh_token: &str) -> Result<DriveTokens, RefreshError> {
        let client = self.discover(None).await.map_err(RefreshError::Provider)?;
        let token = client
            .exchange_refresh_token(&RefreshToken::new(refresh_token.to_owned()))
            .map_err(|error| RefreshError::Provider(rejected(error)))?
            .request_async(&*self.http)
            .await
            .map_err(|error| match error {
                RequestTokenError::ServerResponse(response)
                    if *response.error() == BasicErrorResponseType::InvalidGrant =>
                {
                    RefreshError::InvalidGrant
                }
                RequestTokenError::Request(transport) => {
                    RefreshError::Provider(openid::transport_error(transport))
                }
                other => RefreshError::Provider(rejected(other)),
            })?;
        Ok(DriveTokens {
            access_token: Zeroizing::new(token.access_token().secret().clone()),
            refresh_token: token
                .refresh_token()
                .map(|rotated| Zeroizing::new(rotated.secret().clone())),
        })
    }

    /// Asks Google to revoke the grant. The token goes in the form body, never in the URL, so no error text and no
    /// log line can carry it.
    pub(crate) async fn revoke(&self, refresh_token: &str) -> Result<(), ProviderError> {
        let body = Zeroizing::new(
            form_urlencoded::Serializer::new(String::new())
                .append_pair("token", refresh_token)
                .finish(),
        );
        let request = http::Request::builder()
            .method(Method::POST)
            .uri(self.revocation_url.as_str())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body.as_bytes().to_vec())
            .map_err(|error| ProviderError::Unavailable(Box::new(error)))?;
        let response = self
            .http
            .send(request)
            .await
            .map_err(openid::transport_error)?;
        let status = response.status();
        if status.is_success() {
            Ok(())
        } else if status.is_server_error() {
            Err(ProviderError::Unavailable(Box::new(StatusError(status))))
        } else {
            Err(rejected(StatusError(status)))
        }
    }
}
