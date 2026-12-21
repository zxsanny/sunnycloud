//! A main server and data servers for the key delivery tests: a real PostgreSQL 18 (`DATABASE_URL`, a superuser
//! URL), real 04 keyrings on temporary volume folders, real X-Wing key pairs from 04's `new_recipient`, and a
//! recording replication double (AZ-4518 owns the real one), and a settable database epoch standing for 05's (a
//! restore is followed by an epoch bump). Data server rows come from the factory below, inserted as the schema owner;
//! enrolment itself is AZ-4511.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use contracts::{
    EpochAdmin, EpochAdminError, HeadReport, Marker, MarkerStatus, RECIPIENT_PUBLIC_KEY_LEN,
    RecipientSecret, ReplicationAccess, ReplicationAccessError, ReplicationLogin, ScramVerifier,
    async_trait,
};
use sc_audit::AuditWriter;
use sc_clock::Timestamp;
use sc_config::Secret;
use sc_db::Db;
use sc_testdb::{MIGRATOR, TestDb, clock_at_start};
use sqlx::Connection;
use sunnycloud_blobstore::{BlobstoreConfig, MasterKeyring};
use sunnycloud_data_server::{DatabaseCertificates, KeyBundleReceiver, MainKeyDelivery};
use tokio::sync::Notify;
use uuid::Uuid;
use zeroize::Zeroizing;

/// The main database's certificate as its folder holds it (only its bytes matter here).
pub const DB_CERTIFICATE: &[u8] =
    b"-----BEGIN CERTIFICATE-----\nMIIBtest\n-----END CERTIFICATE-----\n";
/// The certificate of a renewal under way, saved without a final newline.
pub const NEXT_DB_CERTIFICATE: &[u8] =
    b"-----BEGIN CERTIFICATE-----\nMIIBnext\n-----END CERTIFICATE-----";
pub const KEY_ONE: [u8; 32] = [0x11; 32];
pub const KEY_TWO: [u8; 32] = [0x22; 32];
pub const OTHER_KEY: [u8; 32] = [0x99; 32];
pub const KEY_THREE: [u8; 32] = [0x33; 32];

/// The database epoch at the start of every test.
pub const EPOCH: i64 = 1_794_052_800;

/// The database epoch as 05 reports it; `restore` stands for a restore followed by `admin epoch-bump`.
pub struct Epoch(AtomicI64);

impl Epoch {
    pub fn new(db_epoch: i64) -> Self {
        Epoch(AtomicI64::new(db_epoch))
    }

    pub fn restore(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl EpochAdmin for Epoch {
    async fn bump_epoch(&self, _: Timestamp) -> Result<i64, EpochAdminError> {
        panic!("21 must not bump the epoch");
    }

    async fn marker_status(&self) -> Result<MarkerStatus, EpochAdminError> {
        let db_epoch = self.0.load(Ordering::SeqCst);
        Ok(MarkerStatus {
            db_epoch,
            marker: Marker::Present(db_epoch),
        })
    }

    async fn head_report(&self) -> Result<HeadReport, EpochAdminError> {
        panic!("21 must not read the feed heads");
    }
}

/// The replication double: records every verifier `set_verifier` applies, in order; with `login_absent` set it
/// answers `LoginAbsent` and records nothing. With `hold_next` set, the next `set_verifier` signals `entered` and
/// waits for `release` before it records. Key delivery never calls `create` or `remove`.
#[derive(Default)]
pub struct RecordingReplication {
    applied: Mutex<Vec<(Uuid, String)>>,
    pub login_absent: AtomicBool,
    pub hold_next: AtomicBool,
    pub entered: Notify,
    pub release: Notify,
}

impl RecordingReplication {
    pub fn applied(&self) -> Vec<(Uuid, String)> {
        self.applied
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl ReplicationAccess for RecordingReplication {
    async fn create(&self, _: Uuid) -> Result<ReplicationLogin, ReplicationAccessError> {
        panic!("key delivery must not create a replication login (enrolment, AZ-4511)");
    }

    async fn set_verifier(
        &self,
        data_server_id: Uuid,
        verifier: &ScramVerifier,
    ) -> Result<(), ReplicationAccessError> {
        if self.login_absent.load(Ordering::SeqCst) {
            return Err(ReplicationAccessError::LoginAbsent);
        }
        if self.hold_next.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.notified().await;
        }
        self.applied
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((data_server_id, verifier.0.clone()));
        Ok(())
    }

    async fn remove(&self, _: Uuid) -> Result<(), ReplicationAccessError> {
        panic!("key delivery must not remove a replication login");
    }
}

/// The verifier of `password` with the salt of `verifier`: equal to `verifier` when it was made from `password`.
pub fn same_password(verifier: &str, password: &str) -> bool {
    use base64::Engine;
    let salt = verifier
        .split(['$', ':'])
        .nth(2)
        .and_then(|salt| base64::engine::general_purpose::STANDARD.decode(salt).ok())
        .and_then(|salt| <[u8; 16]>::try_from(salt).ok());
    salt.is_some_and(|salt| {
        sunnycloud_data_server::scram_verifier(password, &salt)
            .expect("verifier")
            .0
            == verifier
    })
}

pub struct Env {
    pub db: TestDb,
    pub api: Db,
    pub scratch: PathBuf,
    pub epoch: Arc<Epoch>,
}

impl Env {
    pub async fn new() -> Env {
        let db = TestDb::clone_template().await;
        let api = db.api().await;
        let scratch = std::env::temp_dir().join(format!("sc-key-delivery-{}", Uuid::new_v4()));
        fs::create_dir_all(&scratch).expect("scratch folder");
        Env {
            db,
            api,
            scratch,
            epoch: Arc::new(Epoch::new(EPOCH)),
        }
    }

    pub fn audit(&self) -> AuditWriter {
        AuditWriter::new(self.api.clone(), clock_at_start())
    }

    /// The main server's `KeyDelivery` over `keyring`.
    pub fn delivery(&self, keyring: MasterKeyring) -> MainKeyDelivery {
        self.recorded_delivery(keyring).0
    }

    /// The main server's `KeyDelivery` over `keyring`, and its replication double.
    pub fn recorded_delivery(
        &self,
        keyring: MasterKeyring,
    ) -> (MainKeyDelivery, Arc<RecordingReplication>) {
        let replication = Arc::new(RecordingReplication::default());
        let delivery = MainKeyDelivery::new(
            self.api.clone(),
            self.audit(),
            clock_at_start(),
            Arc::new(keyring),
            replication.clone(),
            self.epoch.clone(),
            DatabaseCertificates::in_folder(self.certificate_folder()),
        );
        (delivery, replication)
    }

    /// The main server's database certificate folder: [`DB_CERTIFICATE`] as `current.crt`, [`NEXT_DB_CERTIFICATE`] as
    /// `next.crt` (a renewal under way) and a file that is not a certificate.
    pub fn certificate_folder(&self) -> PathBuf {
        let folder = self.scratch.join("db-certificates");
        fs::create_dir_all(&folder).expect("certificate folder");
        fs::write(folder.join("current.crt"), DB_CERTIFICATE).expect("certificate");
        fs::write(folder.join("next.crt"), NEXT_DB_CERTIFICATE).expect("next certificate");
        fs::write(folder.join("server.key.not-a-certificate"), b"ignored").expect("other file");
        folder
    }

    /// A main server on its own volume folder `name`, with key `i + 1` read from `keys[i]`, loaded and verified.
    pub async fn main_keyring(&self, name: &str, keys: &[&[u8; 32]]) -> MasterKeyring {
        let volume = self.scratch.join(name).join("volume");
        fs::create_dir_all(&volume).expect("main volume");
        let mut ring = Vec::new();
        for (index, key) in keys.iter().enumerate() {
            let path = self.scratch.join(format!("{name}-k{}.key", index + 1));
            fs::write(&path, key).expect("key file");
            ring.push(format!("{}={}", index + 1, path.display()));
        }
        let first = self.scratch.join(format!("{name}-k1.key"));
        let config = config(&volume, &first, Some(ring.join(",")));
        let keyring = MasterKeyring::new(config, self.api.clone(), self.audit());
        keyring.load_and_verify().await.expect("main server start");
        keyring
    }

    /// Inserts a data server row as the schema owner: `enrolled` (with `public_key`, under the epoch `EPOCH`),
    /// `waiting_for_join` or `revoked`, holding `confirmed` key ids.
    pub async fn data_server_row(&self, state: &str, public_key: &[u8], confirmed: &[i16]) -> Uuid {
        let id = Uuid::new_v4();
        let secret_hash = [Uuid::new_v4().into_bytes(), Uuid::new_v4().into_bytes()].concat();
        let (join_hash, token_hash, key, revoked) = match state {
            "enrolled" => (None, Some(secret_hash), Some(public_key.to_vec()), false),
            "waiting_for_join" => (Some(secret_hash), None, None, false),
            _ => (None, None, Some(public_key.to_vec()), true),
        };
        let mut conn = self.db.conn_as(MIGRATOR).await;
        sqlx::query(
            "INSERT INTO data_servers (id, name, state, added_at, join_code_hash, join_code_expires_at, \
             enrolled_at, token_hash, public_key, confirmed_key_ids, revoked_at, epoch_at_enrol, \
             replication_login, replication_slot) \
             VALUES ($1, 'fixture', $2, '2026-11-05T12:00:00Z', $3, \
             CASE WHEN $3::bytea IS NULL THEN NULL ELSE '2026-11-06T12:00:00Z'::timestamptz END, \
             CASE WHEN $2 = 'enrolled' THEN '2026-11-05T12:00:00Z'::timestamptz END, $4, $5, $6, \
             CASE WHEN $7 THEN '2026-11-05T13:00:00Z'::timestamptz END, \
             CASE WHEN $2 = 'enrolled' THEN $8::bigint END, \
             CASE WHEN $2 <> 'waiting_for_join' THEN 'ds_repl_' || replace($1::text, '-', '') END, \
             CASE WHEN $2 <> 'waiting_for_join' THEN 'ds_slot_' || replace($1::text, '-', '') END)",
        )
        .bind(id)
        .bind(state)
        .bind(join_hash)
        .bind(token_hash)
        .bind(key)
        .bind(confirmed)
        .bind(revoked)
        .bind(EPOCH)
        .execute(&mut conn)
        .await
        .expect("insert data server row");
        conn.close().await.expect("close owner connection");
        id
    }

    /// Revokes an enrolled row as the schema owner, as AZ-4511's revoke leaves it (its pending verifier cleared).
    pub async fn revoke(&self, id: Uuid) {
        let mut conn = self.db.conn_as(MIGRATOR).await;
        sqlx::query(
            "UPDATE data_servers SET state = 'revoked', token_hash = NULL, pending_token_hash = NULL, \
             rotation_requested_at = NULL, revoked_at = '2026-11-05T13:00:00Z', \
             pending_password_verifier = NULL, pending_password_version = NULL WHERE id = $1",
        )
        .bind(id)
        .execute(&mut conn)
        .await
        .expect("revoke data server row");
        conn.close().await.expect("close owner connection");
    }

    /// The row's password columns: pending verifier, pending version, live version, confirmed bundle version.
    pub async fn passwords(
        &self,
        id: Uuid,
    ) -> (Option<String>, Option<i64>, Option<i64>, Option<i64>) {
        let mut conn = self.db.admin().await;
        let row = sqlx::query_as(
            "SELECT pending_password_verifier, pending_password_version, live_password_version, \
             confirmed_bundle_version FROM data_servers WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&mut conn)
        .await
        .expect("read password columns");
        conn.close().await.expect("close admin connection");
        row
    }

    /// The row's `bundle_version`, `confirmed_key_ids` and whether `last_contact_at` is set.
    pub async fn row(&self, id: Uuid) -> (Option<i64>, Vec<i16>, bool) {
        let mut conn = self.db.admin().await;
        let row = sqlx::query_as(
            "SELECT bundle_version, confirmed_key_ids, last_contact_at IS NOT NULL FROM data_servers WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&mut conn)
        .await
        .expect("read data server row");
        conn.close().await.expect("close admin connection");
        row
    }

    pub async fn count(&self, sql: &str) -> i64 {
        self.db.admin_count(sql).await
    }

    pub async fn finish(self) {
        let Env {
            db, api, scratch, ..
        } = self;
        drop(api);
        if let Err(error) = fs::remove_dir_all(&scratch) {
            eprintln!("scratch {} not removed: {error}", scratch.display());
        }
        assert_eq!(db.finish().await, 0, "connections left open");
    }
}

/// A data server: its volume, key folder, state folder and key pair.
pub struct DataServer {
    pub volume: PathBuf,
    pub folder: PathBuf,
    pub state: PathBuf,
    pub secret: RecipientSecret,
    pub public: [u8; RECIPIENT_PUBLIC_KEY_LEN],
}

impl DataServer {
    pub fn new(env: &Env, name: &str) -> Self {
        let volume = env.scratch.join(name).join("volume");
        fs::create_dir_all(&volume).expect("data server volume");
        let mut server = DataServer {
            volume,
            folder: env.scratch.join(name).join("keys"),
            state: env.scratch.join(name).join("state"),
            secret: RecipientSecret(Zeroizing::new([0; 32])),
            public: [0; RECIPIENT_PUBLIC_KEY_LEN],
        };
        let (secret, public) = server.keyring(env).new_recipient().expect("key pair");
        server.secret = secret;
        server.public = public;
        server
    }

    /// A fresh keyring of this server over its key folder.
    pub fn keyring(&self, env: &Env) -> MasterKeyring {
        let unused = env.scratch.join("not-read.key");
        MasterKeyring::with_key_folder(
            config(&self.volume, &unused, None),
            self.folder.clone(),
            env.api.clone(),
            env.audit(),
        )
    }

    /// The receiver of a data server known as `id` that holds `secret`, over a fresh keyring of this server.
    pub fn receiver(&self, env: &Env, id: Uuid, secret: &RecipientSecret) -> KeyBundleReceiver {
        self.receiver_over(id, secret, Arc::new(self.keyring(env)))
    }

    /// The receiver of a data server known as `id` that holds `secret`, over `keyring` (its running keyring).
    pub fn receiver_over(
        &self,
        id: Uuid,
        secret: &RecipientSecret,
        keyring: Arc<MasterKeyring>,
    ) -> KeyBundleReceiver {
        KeyBundleReceiver::new(
            id,
            RecipientSecret(Zeroizing::new(*secret.0)),
            keyring,
            &self.state,
        )
    }

    /// The state folder of this server's enrolment as `id`.
    pub fn state_of(&self, id: Uuid) -> PathBuf {
        self.state.join(id.to_string())
    }

    /// A text file of the state folder of the enrolment `id`, `None` when absent.
    pub fn state_file(&self, id: Uuid, name: &str) -> Option<String> {
        match fs::read_to_string(self.state_of(id).join(name)) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("read {name}: {error}"),
        }
    }

    /// Every file of the key folder, the key check and the state folders, by path: bytes.
    pub fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let check = self.volume.join(".keycheck");
        if check.exists() {
            files.insert(check.clone(), fs::read(&check).expect("read key check"));
        }
        for folder in [&self.folder, &self.state] {
            add_files(folder, &mut files);
        }
        files
    }
}

fn add_files(folder: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
    if !folder.exists() {
        return;
    }
    for entry in fs::read_dir(folder).expect("folder") {
        let path = entry.expect("folder entry").path();
        if path.is_dir() {
            add_files(&path, files);
        } else {
            files.insert(path.clone(), fs::read(&path).expect("read"));
        }
    }
}

fn config(volume: &Path, key_file: &Path, ring: Option<String>) -> BlobstoreConfig {
    BlobstoreConfig {
        blob_root: Some(volume.to_string_lossy().into_owned()),
        retention: Duration::from_secs(7 * 86_400),
        orphan_sweep_age: Duration::from_secs(86_400),
        orphan_mode: "report".to_owned(),
        orphan_sweep_interval: Duration::from_secs(3600),
        blob_free_reserve: 0,
        blob_free_reserve_percent: 100,
        blob_space_limit: None,
        gc_interval: Duration::from_secs(60),
        gc_batch: 100,
        gc_claim_lease: Duration::from_secs(60),
        gc_cycle_budget: Duration::from_secs(60),
        scrub_interval: Duration::from_secs(3600),
        scrub_cycle_budget: Duration::from_secs(60),
        scrub_max_rate: 1 << 20,
        scrub_pause_active_streams: 1,
        blob_sync_coalesce_delay: Duration::ZERO,
        blob_preallocate: false,
        blob_read_ahead_chunks: 1,
        blob_io_threads: None,
        master_key_file: Secret::new(key_file.to_string_lossy().into_owned()),
        master_key_ring: ring,
        master_key_current: None,
    }
}
