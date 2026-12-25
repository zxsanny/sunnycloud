//! A sign-in world whose `oidc` provider is checked (AZ-4824), with the check job and a real master keyring.

use std::sync::Arc;
use std::time::Duration;

use contracts::{AccountAdmin, AccountFilter, Page, SignInCheck, SignInError, SignInOutcome};
use sc_clock::Clock;
use sqlx::PgConnection;
use sunnycloud_blobstore::MasterKeyring;
use sunnycloud_identity::{IdentityConfig, IdentitySignInChecks};
use uuid::Uuid;

use super::accounts::accounts;
use super::drive;
use super::sign_in::{CLIENT_IP, HOST, OIDC, World, params, world_with};

pub const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub struct Checked {
    pub world: World,
    pub checks: IdentitySignInChecks,
    pub keyring: Arc<MasterKeyring>,
    _scratch: tempfile::TempDir,
}

pub fn checks(
    world: &World,
    config: &IdentityConfig,
    keyring: &Arc<MasterKeyring>,
) -> IdentitySignInChecks {
    IdentitySignInChecks::new(
        world.harness.api.clone(),
        world.harness.clock.clone(),
        config,
        keyring.clone(),
        world.harness.audit(),
    )
    .expect("sign-in checks")
}

pub async fn checked_world() -> Checked {
    let mut world = world_with(|config| {
        config.oidc_sign_in_check = Some(true);
        config.provider_timeout = Duration::from_millis(400);
        config.access_token_ttl = Duration::from_secs(30 * 24 * 60 * 60);
        config.login_code_ttl = INTERVAL * 4;
    })
    .await;
    let scratch = tempfile::tempdir().expect("scratch key folder");
    let keyring = Arc::new(drive::master_keyring(&world.harness, scratch.path()).await);
    world.service = world
        .service
        .with_sign_in_checks(&world.harness.config, keyring.clone());
    let checks = checks(&world, &world.harness.config, &keyring);
    Checked {
        world,
        checks,
        keyring,
        _scratch: scratch,
    }
}

impl Checked {
    pub async fn sign_in(
        &self,
        provider: &str,
        subject: &str,
    ) -> Result<SignInOutcome, SignInError> {
        let (url, binding) = self.world.begin(provider).await;
        let callback = params(self.world.idp.authorize(&url, subject));
        self.world
            .service
            .complete(provider, callback, &binding, HOST, CLIENT_IP)
            .await
    }

    /// An account whose person has signed in once through the checked provider.
    pub async fn person(&mut self, subject: &str) -> Uuid {
        let account = self.world.known_identity(OIDC, subject).await;
        self.sign_in(OIDC, subject).await.expect("first sign-in");
        account
    }

    pub async fn check(&self) -> u64 {
        let now = self.world.harness.clock.now_utc();
        self.checks.check_due(now).await.expect("check cycle")
    }

    /// What the admin's list says about `account`.
    pub async fn listed(&self, account: Uuid) -> SignInCheck {
        let page = Page {
            offset: 0,
            limit: 50,
        };
        accounts(&self.world.harness)
            .list_accounts(AccountFilter::default(), page)
            .await
            .expect("list accounts")
            .into_iter()
            .find(|row| row.id == account)
            .expect("the account is listed")
            .sign_in_check
    }

    pub fn later(&self, by: Duration) {
        self.world.harness.clock.tick(by);
        let secs = i64::try_from(by.as_secs()).expect("a short time");
        self.world.idp.behave(|idp| idp.elapsed_secs += secs);
    }

    pub fn refreshes(&self) -> usize {
        self.world.idp.hits("/token")
    }

    pub async fn finish(self) {
        let Checked {
            world,
            checks,
            keyring,
            _scratch,
        } = self;
        drop((checks, keyring));
        world.finish().await;
    }
}

/// `(state, sealed token, whether it is confirmed)` of the account's checked identity.
pub async fn grant(
    conn: &mut PgConnection,
    account: Uuid,
) -> Option<(String, Option<Vec<u8>>, bool)> {
    sqlx::query_as(
        "SELECT state, sealed_refresh_token, confirmed_at IS NOT NULL FROM provider_sign_in_grants \
         WHERE account_id = $1",
    )
    .bind(account)
    .fetch_optional(conn)
    .await
    .expect("read the sign-in grant")
}

pub async fn live_sessions(conn: &mut PgConnection, account: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM sessions WHERE account_id = $1 AND revoked_at IS NULL")
        .bind(account)
        .fetch_one(conn)
        .await
        .expect("count live sessions")
}
