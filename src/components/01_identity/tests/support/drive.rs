//! The Google Drive connection service (AZ-4722) on the harness: the in-process provider stands in for Google
//! (discovery, code and refresh grants, `/revoke`), 04's real master keyring seals the refresh token, and one
//! account signs in with one session.

use std::path::Path;
use std::sync::Arc;

use contracts::{BrowserBinding, CallbackParams, Principal, PrincipalKind};
use sc_config::Secret;
use sqlx::PgConnection;
use sunnycloud_blobstore::{BlobstoreConfig, MasterKeyring};
use sunnycloud_identity::{GoogleDriveConfig, IdentityConfig, IdentityDriveConnections};
use tempfile::TempDir;
use uuid::Uuid;

use super::provider::FakeProvider;
use super::sessions::principal;
use super::{Harness, START, fixtures, load_settings};

pub const DRIVE_CLIENT_ID: &str = "drive-client.apps.googleusercontent.test";
pub const GOOGLE_EMAIL: &str = "person@gmail.test";
pub const CALLBACK_URL: &str = "https://sunnycloud.test/api/v1/imports/google-drive/callback";
const MASTER_KEY: [u8; 32] = [0x5a; 32];

pub struct DriveWorld {
    pub harness: Harness,
    pub idp: FakeProvider,
    pub service: IdentityDriveConnections,
    pub keyring: Arc<MasterKeyring>,
    pub conn: PgConnection,
    /// A browser session of the world's account.
    pub person: Principal,
    _scratch: TempDir,
}

pub async fn drive_world() -> DriveWorld {
    drive_world_with(|_| {}).await
}

/// The world with `change` applied to the identity config after the Drive client was pointed at the provider.
pub async fn drive_world_with(change: impl FnOnce(&mut IdentityConfig)) -> DriveWorld {
    let mut harness = Harness::new().await;
    let idp = FakeProvider::start(START.as_unix_micros() / 1_000_000).await;
    harness.config.allow_plain_http_dev = true;
    harness.config.google_drive = Some(GoogleDriveConfig {
        client_id: Secret::new(DRIVE_CLIENT_ID.to_owned()),
        client_secret: Secret::new("drive-client-secret".to_owned()),
        issuer: idp.base_url(),
        revocation_url: format!("{}/revoke", idp.base_url()),
    });
    change(&mut harness.config);
    let scratch = tempfile::tempdir().expect("scratch key folder");
    let keyring = Arc::new(master_keyring(&harness, scratch.path()).await);
    let service = IdentityDriveConnections::new(
        harness.api.clone(),
        harness.clock.clone(),
        &harness.config,
        keyring.clone(),
        harness.audit(),
    )
    .expect("drive service");
    let mut conn = harness.fixture_conn().await;
    let account = Uuid::new_v4();
    fixtures::account(&mut conn, account, START.as_unix_micros()).await;
    DriveWorld {
        harness,
        idp,
        service,
        keyring,
        conn,
        person: principal(account, Uuid::new_v4(), PrincipalKind::Session),
        _scratch: scratch,
    }
}

/// A verified keyring on a fresh volume, as the server's start leaves it.
pub async fn master_keyring(harness: &Harness, folder: &Path) -> MasterKeyring {
    let key_file = folder.join("master.key");
    std::fs::write(&key_file, MASTER_KEY).expect("write the master key");
    let volume = folder.join("volume");
    std::fs::create_dir(&volume).expect("create the volume");
    let root = volume.to_string_lossy().into_owned();
    let settings = load_settings(&[("SUNNYCLOUD_BLOB_ROOT", root.as_str())]);
    let config = BlobstoreConfig {
        master_key_file: Secret::new(key_file.to_string_lossy().into_owned()),
        ..BlobstoreConfig::from_settings(&settings)
    };
    let keyring = MasterKeyring::new(config, harness.api.clone(), harness.audit());
    contracts::MasterKeyring::load_and_verify(&keyring)
        .await
        .expect("load the master key");
    keyring
}

/// `begin` for `starter`, then the person consents at the provider as `GOOGLE_EMAIL` (verified): the callback's
/// parameters and the browser binding `begin` set.
pub async fn consent(world: &DriveWorld, starter: &Principal) -> (CallbackParams, BrowserBinding) {
    use contracts::DriveConnectionService;
    let redirect = world.service.begin(starter).await.expect("begin");
    let callback = world
        .idp
        .authorize_with(&redirect.url, "google-subject-1", |grant| {
            grant.email = Some((GOOGLE_EMAIL.to_owned(), true));
        });
    (CallbackParams(callback), redirect.browser_binding)
}

/// The sealed refresh token row of `account`, read as the schema owner: `(bytes, key id, state)`.
pub async fn stored_row(conn: &mut PgConnection, account: Uuid) -> Option<(Vec<u8>, i16, String)> {
    sqlx::query_as(
        "SELECT sealed_refresh_token, master_key_id, state FROM google_drive_connections WHERE account_id = $1",
    )
    .bind(account)
    .fetch_optional(conn)
    .await
    .expect("read the drive connection")
}
