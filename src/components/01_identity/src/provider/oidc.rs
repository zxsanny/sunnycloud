//! Generic OpenID Connect (Google included): discovery from the configured issuer, authorization code with
//! PKCE, and the id-token checks of `openidconnect` (see `openid`). The identity is the `sub` claim.

use std::sync::Arc;

use contracts::async_trait;
use oauth2::PkceCodeChallenge;
use openidconnect::core::{CoreClient, CoreResponseType, CoreTokenResponse};
use openidconnect::{
    AuthenticationFlow, AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce,
    OAuth2TokenResponse, PkceCodeVerifier, RedirectUrl, RefreshToken, RequestTokenError, Scope,
};
use sc_clock::Clock;
use sc_config::Reason;
use zeroize::Zeroizing;

use super::openid::{self, Discovered};
use super::{
    AuthorizationRequest, CodeExchange, ProviderClient, ProviderError, ProviderIdentity,
    ProviderToken, RefreshError, invalid,
};
use crate::config::ProviderConfig;
use crate::error::IdentityError;
use crate::outbound::OutboundClient;

/// How a provider is asked for a refresh token, which a later check redeems.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckKind {
    /// Google: `access_type=offline`. It knows no `offline_access` scope.
    Google,
    /// The standard `offline_access` scope.
    Standard,
}

impl CheckKind {
    pub(crate) fn of(provider: &ProviderConfig) -> Self {
        if provider.is_google() {
            CheckKind::Google
        } else {
            CheckKind::Standard
        }
    }
}

pub(crate) struct OidcClient {
    http: Arc<OutboundClient>,
    clock: Arc<dyn Clock>,
    issuer: IssuerUrl,
    client_id: ClientId,
    client_secret: ClientSecret,
    read_email: bool,
    check: Option<CheckKind>,
}

impl OidcClient {
    pub(crate) fn new(
        index: usize,
        config: &ProviderConfig,
        http: Arc<OutboundClient>,
        clock: Arc<dyn Clock>,
        read_email: bool,
        check: Option<CheckKind>,
    ) -> Result<Self, IdentityError> {
        let issuer = config
            .issuer
            .clone()
            .ok_or_else(|| invalid(index, "issuer", Reason::MissingRequired))?;
        Ok(OidcClient {
            http,
            clock,
            issuer: IssuerUrl::new(issuer)
                .map_err(|_| invalid(index, "issuer", Reason::WrongType))?,
            client_id: ClientId::new(config.client_id.clone()),
            client_secret: ClientSecret::new(config.client_secret.expose().clone()),
            read_email,
            check,
        })
    }

    async fn discover(&self) -> Result<Discovered, ProviderError> {
        let metadata = openid::discover(&self.http, &self.issuer).await?;
        Ok(CoreClient::from_provider_metadata(
            metadata,
            self.client_id.clone(),
            Some(self.client_secret.clone()),
        ))
    }

    async fn discover_for(&self, redirect_uri: &str) -> Result<Discovered, ProviderError> {
        let redirect = RedirectUrl::new(redirect_uri.to_owned())
            .map_err(|error| ProviderError::Unavailable(Box::new(error)))?;
        Ok(self.discover().await?.set_redirect_uri(redirect))
    }
}

fn token_of(response: &CoreTokenResponse) -> Option<ProviderToken> {
    response
        .refresh_token()
        .map(|token| ProviderToken::new(Zeroizing::new(token.secret().clone())))
}

#[async_trait]
impl ProviderClient for OidcClient {
    async fn authorization_url(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<String, ProviderError> {
        let client = self.discover_for(request.redirect_uri).await?;
        let challenge = PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(
            request.pkce_verifier.to_owned(),
        ));
        let (state, nonce) = (request.state.to_owned(), request.nonce.to_owned());
        let mut authorize = client
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                move || CsrfToken::new(state),
                move || Nonce::new(nonce),
            )
            .add_scope(Scope::new("email".to_owned()))
            .add_scope(Scope::new("profile".to_owned()))
            .set_pkce_challenge(challenge);
        // Without the consent page a provider gives a refresh token only the first time.
        authorize = match self.check {
            Some(CheckKind::Google) => authorize
                .add_extra_param("access_type", "offline")
                .add_extra_param("prompt", "consent"),
            Some(CheckKind::Standard) => authorize
                .add_scope(Scope::new("offline_access".to_owned()))
                .add_extra_param("prompt", "consent"),
            None => authorize,
        };
        let (url, _, _) = authorize.url();
        Ok(url.into())
    }

    async fn identity(
        &self,
        exchange: &CodeExchange<'_>,
    ) -> Result<ProviderIdentity, ProviderError> {
        let client = self.discover_for(exchange.redirect_uri).await?;
        let token = client
            .exchange_code(AuthorizationCode::new(exchange.code.to_owned()))
            .map_err(|error| ProviderError::Rejected(Box::new(error)))?
            .set_pkce_verifier(PkceCodeVerifier::new(exchange.pkce_verifier.to_owned()))
            .request_async(&*self.http)
            .await
            .map_err(|error| match error {
                RequestTokenError::Request(transport) => openid::transport_error(transport),
                other => ProviderError::Rejected(Box::new(other)),
            })?;
        let identity = openid::validated_identity(
            &client,
            &token,
            exchange.nonce,
            self.clock.as_ref(),
            self.read_email,
        )?;
        Ok(ProviderIdentity {
            refresh_token: self.check.and_then(|_| token_of(&token)),
            ..identity
        })
    }

    async fn refresh(&self, token: &ProviderToken) -> Result<Option<ProviderToken>, RefreshError> {
        let client = self.discover().await.map_err(RefreshError::Provider)?;
        let token = RefreshToken::new(token.expose().to_owned());
        let answer = openid::refresh(&client, &self.http, &token).await?;
        Ok(token_of(&answer))
    }

    async fn probe(&self) -> Result<(), ProviderError> {
        openid::discover(&self.http, &self.issuer).await.map(drop)
    }
}
