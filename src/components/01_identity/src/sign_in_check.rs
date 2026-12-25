//! Asks the sign-in providers whether each person's sign-in is still valid (AZ-4824), so someone removed at the
//! company's provider loses access without an admin.
//!
//! A sign-in leaves the provider's refresh token, sealed by 04's master key ([`GrantKeeper`]). The job
//! ([`IdentitySignInChecks`]) redeems it every `sign_in_check_interval`. Only `invalid_grant` counts as a refusal: it
//! ends the person's sessions and devices and marks the identity, while the account stays active. Any other failure
//! ends nothing (AC-21: an outage signs nobody out).

use std::collections::HashMap;
use std::str;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    BlobError, CycleStats, Fault, Janitor, JanitorError, SealedSecret, SecretSealer, async_trait,
};
use sc_audit::AuditWriter;
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_observability::{log_error, log_info, log_warn};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::config::{IdentityConfig, ProviderConfig};
use crate::error::IdentityError;
use crate::provider::{self, ProviderClient, ProviderError, ProviderToken, RefreshError};
use crate::sign_in_grant_repo::{self, CheckedClient, DueGrant, SealedGrant};

/// How soon a check that got no usable answer is repeated.
const RETRY: Duration = Duration::from_secs(15 * 60);
/// A cycle starts no further check after this long; the next cycle goes on. It bounds the wait of a shutdown.
const CYCLE_BUDGET: Duration = Duration::from_secs(60);

impl IdentityConfig {
    /// Google by default (D82): other providers often give a token that ends with the browser session, and a check
    /// would sign everybody out. The operator can say otherwise.
    pub(crate) fn checks_sign_ins_of(&self, provider: &ProviderConfig) -> bool {
        provider.kind == "oidc" && self.oidc_sign_in_check.unwrap_or(provider.is_google())
    }
}

/// The providers of `config` whose sign-ins are checked.
fn checked_clients(config: &IdentityConfig) -> Vec<CheckedClient> {
    config
        .providers
        .iter()
        .filter(|provider| config.checks_sign_ins_of(provider))
        .filter_map(|provider| {
            Some(CheckedClient {
                provider: provider.key.clone(),
                issuer: provider.issuer.clone()?,
                client_id: provider.client_id.clone(),
            })
        })
        .collect()
}

fn after(at: Timestamp, by: Duration) -> Result<Timestamp, IdentityError> {
    at.checked_add(by).ok_or(IdentityError::TimeOutOfRange)
}

/// The token is bound to its identity: a sealed token copied to another row does not open.
fn token_aad(identity: Uuid) -> Vec<u8> {
    [b"sign-in-refresh-token|".as_slice(), identity.as_bytes()].concat()
}

/// Seals the token a sign-in brought.
pub(crate) struct GrantKeeper {
    sealer: Arc<dyn SecretSealer>,
    clients: HashMap<String, CheckedClient>,
    interval: Duration,
}

impl GrantKeeper {
    pub(crate) fn new(config: &IdentityConfig, sealer: Arc<dyn SecretSealer>) -> Self {
        GrantKeeper {
            sealer,
            clients: checked_clients(config)
                .into_iter()
                .map(|client| (client.provider.clone(), client))
                .collect(),
            interval: config.sign_in_check_interval,
        }
    }

    /// The row to store for a sign-in through `provider`; `None` when that provider is not checked.
    pub(crate) fn seal(
        &self,
        provider: &str,
        identity: Uuid,
        token: &ProviderToken,
        now: Timestamp,
    ) -> Result<Option<SealedGrant>, IdentityError> {
        let Some(client) = self.clients.get(provider) else {
            return Ok(None);
        };
        let sealed = self
            .sealer
            .seal(&token_aad(identity), token.expose().as_bytes())
            .map_err(IdentityError::TokenNotSealed)?;
        Ok(Some(SealedGrant {
            issuer: client.issuer.clone(),
            client_id: client.client_id.clone(),
            sealed_refresh_token: sealed.bytes,
            master_key_id: sealed.master_key_id,
            next_check_at: after(now, self.interval)?,
        }))
    }
}

/// What became of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Checked {
    Done,
    /// The provider gave no answer about the person: the others wait for the next cycle.
    NoAnswer,
}

pub struct IdentitySignInChecks {
    db: Db,
    clock: Arc<dyn Clock>,
    sealer: Arc<dyn SecretSealer>,
    audit: AuditWriter,
    clients: Vec<(CheckedClient, Arc<dyn ProviderClient>)>,
    interval: Duration,
    provider_timeout: Duration,
}

impl IdentitySignInChecks {
    /// Builds the clients of the checked providers. Opens no connection.
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        config: &IdentityConfig,
        sealer: Arc<dyn SecretSealer>,
        audit: AuditWriter,
    ) -> Result<Self, IdentityError> {
        let mut built: HashMap<_, _> = provider::build_all(config, &clock)?.into_iter().collect();
        let clients = checked_clients(config)
            .into_iter()
            .filter_map(|client| {
                let provider = built.remove(&client.provider)?;
                Some((client, provider))
            })
            .collect();
        Ok(IdentitySignInChecks {
            db,
            clock,
            sealer,
            audit,
            clients,
            interval: config.sign_in_check_interval,
            provider_timeout: config.provider_timeout,
        })
    }

    /// Checks everybody who is due at `now`; returns how many were asked about.
    pub async fn check_due(&self, now: Timestamp) -> Result<u64, IdentityError> {
        let clients: Vec<_> = self
            .clients
            .iter()
            .map(|(client, _)| client.clone())
            .collect();
        sign_in_grant_repo::forget_unchecked(&self.db, &clients)
            .await
            .map_err(IdentityError::Database)?;
        let started = self.clock.monotonic();
        let mut asked = 0;
        for (client, provider) in &self.clients {
            while self.clock.monotonic().saturating_duration_since(started) < CYCLE_BUDGET {
                let retry_at = after(now, RETRY)?;
                let Some(due) = sign_in_grant_repo::claim_due(&self.db, client, now, retry_at)
                    .await
                    .map_err(IdentityError::Database)?
                else {
                    break;
                };
                asked += 1;
                if self
                    .check(&client.provider, provider.as_ref(), &due)
                    .await?
                    == Checked::NoAnswer
                {
                    break;
                }
            }
        }
        Ok(asked)
    }

    async fn check(
        &self,
        key: &str,
        provider: &dyn ProviderClient,
        due: &DueGrant,
    ) -> Result<Checked, IdentityError> {
        let Some(token) = self.open(due)? else {
            log_warn!(
                "sign-in not checked: its token does not open",
                account_id = due.account_id
            );
            sign_in_grant_repo::forget_confirmation(&self.db, due)
                .await
                .map_err(IdentityError::Database)?;
            return Ok(Checked::Done);
        };
        let answer = tokio::time::timeout(self.provider_timeout, provider.refresh(&token)).await;
        let class = match answer {
            Ok(Ok(rotated)) => {
                self.confirm(due, rotated.unwrap_or(token)).await?;
                return Ok(Checked::Done);
            }
            Ok(Err(RefreshError::InvalidGrant)) => {
                self.refuse(due).await?;
                return Ok(Checked::Done);
            }
            Ok(Err(RefreshError::Provider(ProviderError::Rejected(_)))) => "rejected",
            Ok(Err(RefreshError::Provider(ProviderError::Unavailable(_)))) | Err(_) => {
                "unavailable"
            }
        };
        tracing::warn!(provider = key, class, "sign-in check got no usable answer");
        Ok(Checked::NoAnswer)
    }

    /// The stored token; `None` when its master key is no longer held.
    fn open(&self, due: &DueGrant) -> Result<Option<ProviderToken>, IdentityError> {
        let sealed = SealedSecret {
            bytes: due.sealed_refresh_token.clone(),
            master_key_id: due.master_key_id,
        };
        let plaintext = match self.sealer.open(&token_aad(due.identity_id), &sealed) {
            Ok(plaintext) => plaintext,
            Err(BlobError::KeyUnavailable) => return Ok(None),
            Err(other) => return Err(IdentityError::TokenNotSealed(other)),
        };
        // A token is text; bytes that are not cannot be one this server stored.
        Ok(str::from_utf8(&plaintext)
            .ok()
            .map(|text| ProviderToken::new(Zeroizing::new(text.to_owned()))))
    }

    /// Stores the confirmation with the token to use next, sealed anew: so every token moves to the current master key
    /// within one interval. If sealing fails the old bytes stay, and at worst the person signs in once more.
    async fn confirm(&self, due: &DueGrant, token: ProviderToken) -> Result<(), IdentityError> {
        let sealed = self
            .sealer
            .seal(&token_aad(due.identity_id), token.expose().as_bytes())
            .inspect_err(|error| {
                log_error!(
                    "a sign-in token was not sealed anew",
                    account_id = due.account_id,
                    err = error
                );
            })
            .ok();
        let next = sealed.as_ref().map_or(
            (due.sealed_refresh_token.as_slice(), due.master_key_id),
            |sealed| (sealed.bytes.as_slice(), sealed.master_key_id),
        );
        let at = self.clock.now_utc();
        sign_in_grant_repo::confirm(&self.db, due, next, at, after(at, self.interval)?)
            .await
            .map_err(IdentityError::Database)
    }

    async fn refuse(&self, due: &DueGrant) -> Result<(), IdentityError> {
        let ended = sign_in_grant_repo::refuse(&self.db, &self.audit, due, self.clock.now_utc())
            .await
            .map_err(|error| IdentityError::RefusalNotApplied(Box::new(error)))?;
        if ended {
            log_info!(
                "the provider refused a sign-in: the person's sessions and devices ended",
                account_id = due.account_id
            );
        }
        Ok(())
    }
}

#[async_trait]
impl Janitor for IdentitySignInChecks {
    fn name(&self) -> &'static str {
        "sign_in_check"
    }

    async fn run_cycle(&self, now: Timestamp) -> Result<CycleStats, JanitorError> {
        let processed = self
            .check_due(now)
            .await
            .map_err(|error| JanitorError::Unexpected(Box::new(error) as Fault))?;
        Ok(CycleStats { processed })
    }
}
