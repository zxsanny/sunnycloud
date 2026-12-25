//! Provider clients: one per provider kind behind [`ProviderClient`], so a further kind is a new implementation
//! and does not change the trait (Sign in with Apple is the third).

mod apple;
mod apple_secret;
mod github;
mod google_drive;
mod oidc;
mod openid;

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use contracts::async_trait;
use sc_clock::Clock;
use sc_config::{KeyProblem, Reason};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::config::{IdentityConfig, ProviderConfig};
use crate::error::IdentityError;
use crate::outbound::OutboundClient;

pub(crate) use google_drive::GoogleDriveClient;

/// What the browser is sent to the provider with. The state, nonce and PKCE verifier are random values the
/// caller stores hashed or sealed; the client derives the PKCE challenge from the verifier.
pub struct AuthorizationRequest<'a> {
    pub redirect_uri: &'a str,
    pub state: &'a str,
    pub nonce: &'a str,
    pub pkce_verifier: &'a str,
}

/// The callback's one-time code and the values it must be redeemed with.
pub struct CodeExchange<'a> {
    pub code: &'a str,
    pub redirect_uri: &'a str,
    pub nonce: &'a str,
    pub pkce_verifier: &'a str,
}

/// Who the provider says the user is. `email` is set only when the client was built to read emails
/// (`IdentityConfig::reads_email`) and the provider marks the address verified; a relay address is no email.
/// `display_name` is the provider's name claim, else its username.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderIdentity {
    pub provider_user_id: String,
    pub email: Option<String>,
    pub display_name: Option<String>,
    /// What asks the provider later whether the sign-in is still valid; only from a client built to be checked.
    pub refresh_token: Option<ProviderToken>,
}

/// A provider's refresh token: cleared from memory when dropped, never in a debug text.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderToken(Zeroizing<String>);

impl ProviderToken {
    pub fn new(text: Zeroizing<String>) -> Self {
        ProviderToken(text)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ProviderToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

#[derive(Debug, Error)]
pub enum ProviderError {
    /// No usable answer: unreachable, refused destination, redirect, oversized or unreadable transport.
    #[error("provider unavailable")]
    Unavailable(#[source] Box<dyn Error + Send + Sync>),
    /// The provider answered and the answer is not acceptable: an error response, a malformed answer, or a
    /// failed id-token check (signature, issuer, audience, nonce, expiry).
    #[error("provider answer rejected")]
    Rejected(#[source] Box<dyn Error + Send + Sync>),
}

/// Why a refresh token gave nothing.
#[derive(Debug, Error)]
pub enum RefreshError {
    /// The provider answered `invalid_grant`: the refresh token is revoked or expired.
    #[error("refresh token refused")]
    InvalidGrant,
    #[error(transparent)]
    Provider(ProviderError),
}

#[derive(Debug, Error)]
#[error("sign-ins of this provider are not checked")]
struct NotChecked;

#[async_trait]
pub trait ProviderClient: Send + Sync {
    /// The provider URL the browser is redirected to.
    async fn authorization_url(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<String, ProviderError>;

    /// Redeems the callback code and returns the validated identity of the user.
    async fn identity(
        &self,
        exchange: &CodeExchange<'_>,
    ) -> Result<ProviderIdentity, ProviderError>;

    /// Asks whether the sign-in behind `token` is still valid; answers the token that replaces it, if any. Only a
    /// client built to be checked can.
    async fn refresh(&self, _token: &ProviderToken) -> Result<Option<ProviderToken>, RefreshError> {
        Err(RefreshError::Provider(ProviderError::Rejected(Box::new(
            NotChecked,
        ))))
    }

    /// Reaches the provider's discovery endpoint (OIDC) or token endpoint (GitHub) through the same outbound
    /// rules as sign-in; used by `doctor`. Any answer short of a server error counts as reachable.
    async fn probe(&self) -> Result<(), ProviderError>;
}

fn invalid(index: usize, field: &str, reason: Reason) -> IdentityError {
    IdentityError::Config(vec![KeyProblem::new(
        format!("providers[{index}].{field}"),
        reason,
    )])
}

/// `read_email` is `IdentityConfig::reads_email`: when it is false the client reads no email at all. `check` is set
/// for a provider whose sign-ins are checked later.
pub(crate) fn build(
    index: usize,
    config: &ProviderConfig,
    http: Arc<OutboundClient>,
    clock: Arc<dyn Clock>,
    read_email: bool,
    check: Option<oidc::CheckKind>,
) -> Result<Arc<dyn ProviderClient>, IdentityError> {
    match config.kind.as_str() {
        "github" => Ok(Arc::new(github::GithubClient::new(
            index, config, http, read_email,
        )?)),
        "oidc" => Ok(Arc::new(oidc::OidcClient::new(
            index, config, http, clock, read_email, check,
        )?)),
        "apple" => Ok(Arc::new(apple::AppleClient::new(
            index, config, http, clock, read_email,
        )?)),
        _ => Err(invalid(index, "kind", Reason::WrongType)),
    }
}

/// A provider's key and its client.
pub(crate) type Keyed = (String, Arc<dyn ProviderClient>);

/// One client per configured provider, in configuration order, over one outbound client. Opens no connection.
pub(crate) fn build_all(
    config: &IdentityConfig,
    clock: &Arc<dyn Clock>,
) -> Result<Vec<Keyed>, IdentityError> {
    let http = Arc::new(
        OutboundClient::new(config.allow_plain_http_dev)
            .map_err(|error| IdentityError::OutboundSetup(Box::new(error)))?,
    );
    let read_email = config.reads_email();
    config
        .providers
        .iter()
        .enumerate()
        .map(|(index, provider)| {
            let check = config
                .checks_sign_ins_of(provider)
                .then(|| oidc::CheckKind::of(provider));
            let client = build(
                index,
                provider,
                Arc::clone(&http),
                Arc::clone(clock),
                read_email,
                check,
            )?;
            Ok((provider.key.clone(), client))
        })
        .collect()
}

/// The domain of Sign in with Apple's private relay: the address forwards mail and identifies nobody, so it is
/// treated as no email (01 §5, AC-55).
const RELAY_DOMAINS: [&str; 1] = ["privaterelay.appleid.com"];

/// Whether `address` is a relay address.
fn is_relay(address: &str) -> bool {
    address.rsplit_once('@').is_some_and(|(_, domain)| {
        RELAY_DOMAINS
            .iter()
            .any(|relay| domain.eq_ignore_ascii_case(relay))
    })
}

/// The provider's name claim, else its username; a blank value counts as absent.
fn display_name(name: Option<&str>, username: Option<&str>) -> Option<String> {
    [name, username]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relay_domain_in_any_case_is_a_relay_address_and_others_are_not() {
        // Arrange
        let addresses = [
            "x1@privaterelay.appleid.com",
            "x1@PrivateRelay.AppleID.com",
            "victim@example.test",
            "privaterelay.appleid.com@example.test",
            "no-at-sign",
        ];

        // Act
        let results = addresses.map(is_relay);

        // Assert
        assert_eq!(results, [true, true, false, false, false]);
    }

    #[test]
    fn display_name_is_the_name_else_the_username_else_none() {
        // Arrange
        let cases = [
            (Some("Ada"), Some("ada")),
            (None, Some("ada")),
            (Some("  "), Some("ada")),
            (None, None),
            (Some(""), Some(" ")),
        ];

        // Act
        let results = cases.map(|(name, username)| display_name(name, username));

        // Assert
        assert_eq!(
            results,
            [
                Some("Ada".to_owned()),
                Some("ada".to_owned()),
                Some("ada".to_owned()),
                None,
                None
            ]
        );
    }
}
