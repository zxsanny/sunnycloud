//! A main server and data servers for the copy tests: a real PostgreSQL 18 (`DATABASE_URL`, a superuser URL) that
//! stands for both the main database and each data server's read-only replica, a real 04 volume, writer and keyring
//! per machine on temporary folders, data server keys installed from the main ring through a real sealed bundle, and
//! a manual clock. Data server rows come from the factory below, inserted as the schema owner (enrolment is AZ-4511).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    BlobPlan, BlobRegistry as _, BlobWriter as _, Due, GcQueue as _, GcReason,
    RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret, RegisterState, SealContext, StoredBlobs as _,
    WrittenOrPlanned,
};
use sc_audit::AuditWriter;
use sc_clock::ManualClock;
use sc_config::Secret;
use sc_db::{Db, Scope};
use sc_testdb::{MIGRATOR, START, TestDb, clock_at_start};
use sqlx::Connection;
use sunnycloud_blobstore::{
    BlobRegistry, BlobstoreConfig, FileBlobWriter, FileStoredBlobs, GcQueue, MasterKeyring,
    SyncBarrier,
};
use sunnycloud_data_server::{
    CopyEngine, CopyPorts, CopySettings, MainCopySource, MainRepairIntake,
};
use uuid::Uuid;

use crate::link::{FakeLink, TestGauge, read_all};

pub const KEY_ONE: [u8; 32] = [0x11; 32];
pub const KEY_TWO: [u8; 32] = [0x22; 32];

/// Short ranges and repair pieces, two lanes, pages of 3, no space rule, pauses of 10 s doubling to 40 s on the manual clock.
pub fn settings() -> CopySettings {
    CopySettings {
        lanes: 2,
        range_size: 64 << 10,
        page_size: 3,
        scan_budget: 10_000,
        space_limit: None,
        free_floor: 0,
        backoff_base: Duration::from_secs(10),
        backoff_max: Duration::from_secs(40),
        piece_size: 20_000,
        check_budget: 1 << 30,
    }
}

/// Deterministic bytes that differ from file to file.
pub fn data(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        })
        .collect()
}

pub struct Env {
    pub db: TestDb,
    pub api: Db,
    pub scratch: PathBuf,
    pub clock: Arc<ManualClock>,
    pub account: Uuid,
    pub main: Main,
}

/// The main server: its volume, keyring (key 1, later key 2), writer, registry, GC queue, copy source and repair
/// intake.
pub struct Main {
    pub config: BlobstoreConfig,
    pub keyring: Arc<MasterKeyring>,
    pub writer: FileBlobWriter,
    pub stored: Arc<FileStoredBlobs>,
    pub source: Arc<MainCopySource>,
    pub intake: Arc<MainRepairIntake>,
}

impl Env {
    pub async fn new() -> Env {
        let db = TestDb::clone_template().await;
        let api = db.api().await;
        let scratch = std::env::temp_dir().join(format!("sc-copy-{}", Uuid::new_v4()));
        let volume = scratch.join("main").join("volume");
        fs::create_dir_all(&volume).expect("main volume");
        let clock = clock_at_start();
        let key_one = scratch.join("main-k1.key");
        fs::write(&key_one, KEY_ONE).expect("key file");
        let config = config(&volume, &key_one, None, None);
        let account = account(&db).await;
        let main = main_on(&api, &config).await;
        Env {
            db,
            api,
            scratch,
            clock,
            account,
            main,
        }
    }

    pub fn audit(&self) -> AuditWriter {
        AuditWriter::new(self.api.clone(), clock_at_start())
    }

    /// The main server again with key 2 added and current, as after a rotation.
    pub async fn rotate_main_key(&mut self) {
        let key_two = self.scratch.join("main-k2.key");
        fs::write(&key_two, KEY_TWO).expect("key file");
        let key_one = self.scratch.join("main-k1.key");
        let volume = self.scratch.join("main").join("volume");
        let ring = format!("2={}", key_two.display());
        self.main = main_on(&self.api, &config(&volume, &key_one, Some(ring), Some(2))).await;
    }

    /// A committed file of `bytes`, written by the main server's writer.
    pub async fn committed(&self, bytes: &[u8]) -> Uuid {
        self.committed_for(self.account, bytes).await
    }

    /// A committed file of `bytes` owned by `account`.
    pub async fn committed_for(&self, account: Uuid, bytes: &[u8]) -> Uuid {
        let written = self
            .main
            .writer
            .write_complete(account, bytes.len() as i64, crate::link::body(bytes))
            .await
            .expect("blob is written");
        let blob_id = written.plan.blob_id;
        self.register(
            account,
            WrittenOrPlanned::Written(written),
            RegisterState::Committed,
        )
        .await;
        blob_id
    }

    /// An upload in progress: its file created, its row `uploading`.
    pub async fn uploading(&self, size: i64) -> Uuid {
        let plan: BlobPlan = self.main.writer.plan(self.account, size).expect("plan");
        let blob_id = plan.blob_id;
        self.main
            .writer
            .create_file(plan.clone(), size, false)
            .await
            .expect("upload file");
        self.register(
            self.account,
            WrittenOrPlanned::Planned(plan),
            RegisterState::Uploading,
        )
        .await;
        blob_id
    }

    async fn register(&self, account: Uuid, blob: WrittenOrPlanned, state: RegisterState) {
        let registry = BlobRegistry::new(&self.main.config, self.clock.clone()).expect("registry");
        self.api
            .run(Scope::Account(account), async |tx| {
                registry.register_in_tx(tx, account, blob, state).await
            })
            .await
            .expect("blob row");
    }

    /// Queues `blob_id` for removal as its owners do: replaced or deleted (kept for the retention time) or removed
    /// with its derived row (collected at once).
    pub async fn queue(&self, blob_id: Uuid, reason: GcReason) {
        let due = match reason {
            GcReason::Replaced | GcReason::Deleted => Due::AfterRetention,
            GcReason::AccountDeleted | GcReason::DerivedRemoved => Due::Now,
        };
        let gc = GcQueue::new(&self.main.config, self.api.clone(), self.clock.clone())
            .expect("gc queue");
        self.api
            .run(Scope::Account(self.account), async |tx| {
                gc.schedule_in_tx(tx, blob_id, reason, due).await
            })
            .await
            .expect("queued");
    }

    /// A derived row (`preview` or `transcode`) naming `blob_id`, as 08 writes it.
    pub async fn derived(&self, blob_id: Uuid, kind: &str) {
        let mut conn = self.db.conn_as(MIGRATOR).await;
        sqlx::query(
            "INSERT INTO derived (account_id, content_hash, kind, params_version, blob_id, media_type, size, \
             created_at) VALUES ($1, $2, $3, 1, $4, 'image/jpeg', 1, '2026-11-05T12:00:00Z')",
        )
        .bind(self.account)
        .bind(Uuid::new_v4().into_bytes().repeat(2))
        .bind(kind)
        .bind(blob_id)
        .execute(&mut conn)
        .await
        .expect("insert derived row");
        conn.close().await.expect("close owner connection");
    }

    /// Marks the main server's file unavailable, as its reader does on a damaged chunk.
    pub async fn mark_unavailable(&self, blob_id: Uuid) {
        self.db
            .admin_exec(&format!(
                "UPDATE blobs SET unavailable_at = '2026-11-05T12:00:00Z' WHERE id = '{blob_id}'"
            ))
            .await;
    }

    /// An enrolled data server row holding `public`, inserted as the schema owner.
    pub async fn data_server_row(&self, public: &[u8]) -> Uuid {
        let id = Uuid::new_v4();
        let token_hash = [Uuid::new_v4().into_bytes(), Uuid::new_v4().into_bytes()].concat();
        let mut conn = self.db.conn_as(MIGRATOR).await;
        sqlx::query(
            "INSERT INTO data_servers (id, name, state, added_at, enrolled_at, token_hash, public_key, \
             confirmed_key_ids) VALUES ($1, 'fixture', 'enrolled', '2026-11-05T12:00:00Z', \
             '2026-11-05T12:00:00Z', $2, $3, '{}')",
        )
        .bind(id)
        .bind(token_hash)
        .bind(public)
        .execute(&mut conn)
        .await
        .expect("insert data server row");
        conn.close().await.expect("close owner connection");
        id
    }

    pub async fn revoke(&self, id: Uuid) {
        self.db
            .admin_exec(&format!(
                "UPDATE data_servers SET state = 'revoked', token_hash = NULL, \
                 revoked_at = '2026-11-05T13:00:00Z' WHERE id = '{id}'"
            ))
            .await;
    }

    /// The main server's stored bytes of `blob_id`.
    pub async fn main_bytes(&self, blob_id: Uuid) -> Vec<u8> {
        read_all(
            self.main
                .stored
                .open_stored(blob_id, None)
                .await
                .expect("main file"),
        )
        .await
    }

    /// An enrolled data server named `name` holding the main server's current ring.
    pub async fn data_server(&self, name: &str) -> DataServer {
        let root = self.scratch.join(name);
        let volume = root.join("volume");
        fs::create_dir_all(&volume).expect("data server volume");
        let unused = self.scratch.join("not-read.key");
        let keyring = Arc::new(MasterKeyring::with_key_folder(
            config(&volume, &unused, None, None),
            root.join("keys"),
            self.api.clone(),
            self.audit(),
        ));
        let (secret, public) = keyring.new_recipient().expect("key pair");
        let id = self.data_server_row(&public).await;
        let stored = Arc::new(
            FileStoredBlobs::new(&config(&volume, &unused, None, None), Arc::clone(&keyring))
                .expect("stored blobs"),
        );
        let server = DataServer {
            id,
            staging: root.join("staging"),
            book: root.join("book"),
            keyring,
            secret,
            public,
            stored,
            gauge: TestGauge::new(&volume),
            link: FakeLink::new(
                Arc::clone(&self.main.source),
                Arc::clone(&self.main.intake),
                id,
            ),
            version: std::sync::atomic::AtomicI64::new(0),
        };
        self.deliver_keys(&server).await;
        server
    }

    /// Seals the main server's current ring to `server` and installs it there, as key delivery does (AZ-4540).
    pub async fn deliver_keys(&self, server: &DataServer) {
        let version = server
            .version
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let context = SealContext {
            data_server_id: server.id,
            version,
        };
        let sealed = self
            .main
            .keyring
            .seal_ring(&server.public, &context, &[])
            .await
            .expect("seal ring");
        server
            .keyring
            .install_sealed_ring(&sealed, &server.secret, &context)
            .await
            .expect("install ring");
    }

    /// The copy engine of `server` with `settings`, as at a (re)start: nothing in memory.
    pub fn engine(&self, server: &DataServer, settings: CopySettings) -> CopyEngine {
        let ports = CopyPorts {
            link: server.link.clone(),
            stored: server.stored.clone(),
            replica: self.api.clone(),
            space: server.gauge.clone(),
            clock: self.clock.clone(),
        };
        CopyEngine::new(server.id, &server.staging, &server.book, ports, settings)
    }

    pub async fn finish(self) {
        let Env {
            db,
            api,
            scratch,
            main,
            ..
        } = self;
        drop((api, main));
        if let Err(error) = fs::remove_dir_all(&scratch) {
            eprintln!("scratch {} not removed: {error}", scratch.display());
        }
        assert_eq!(db.finish().await, 0, "connections left open");
    }
}

/// One data server: its id, volume, staging and book roots, keyring, key pair, 04 stored-form port, gauge and link.
pub struct DataServer {
    pub id: Uuid,
    pub staging: PathBuf,
    /// The root of the owners files and the removal keeper's files (AZ-4514).
    pub book: PathBuf,
    pub keyring: Arc<MasterKeyring>,
    pub secret: RecipientSecret,
    pub public: [u8; RECIPIENT_PUBLIC_KEY_LEN],
    pub stored: Arc<FileStoredBlobs>,
    pub gauge: Arc<TestGauge>,
    pub link: Arc<FakeLink>,
    version: std::sync::atomic::AtomicI64,
}

impl DataServer {
    /// The data server holds `blob_id`, with exactly the main server's stored bytes.
    pub async fn holds(&self, env: &Env, blob_id: Uuid) -> bool {
        match self.stored.open_stored(blob_id, None).await {
            Ok(body) => read_all(body).await == env.main_bytes(blob_id).await,
            Err(contracts::BlobError::BlobMissing) => false,
            Err(error) => panic!("held file not read: {error}"),
        }
    }

    /// The staged bytes of `blob_id`, 0 when none.
    pub fn staged(&self, blob_id: Uuid) -> u64 {
        let path = self
            .staging
            .join(self.id.to_string())
            .join(format!("{blob_id}.part"));
        match fs::metadata(path) {
            Ok(meta) => meta.len(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
            Err(error) => panic!("staged file: {error}"),
        }
    }
}

async fn main_on(api: &Db, config: &BlobstoreConfig) -> Main {
    let audit = AuditWriter::new(api.clone(), clock_at_start());
    let keyring = Arc::new(MasterKeyring::new(config.clone(), api.clone(), audit));
    keyring
        .load_and_verify()
        .await
        .expect("main keyring starts");
    let writer = FileBlobWriter::new(
        config,
        Arc::clone(&keyring),
        SyncBarrier::new(Duration::ZERO),
    )
    .expect("writer");
    let stored = Arc::new(
        FileStoredBlobs::new(config, Arc::clone(&keyring))
            .expect("stored blobs")
            .with_unavailable_marks(api.clone()),
    );
    let source = Arc::new(MainCopySource::new(api.clone(), stored.clone()));
    let offers = volume_root(config).join("offers");
    let intake = Arc::new(MainRepairIntake::new(
        api.clone(),
        stored.clone(),
        AuditWriter::new(api.clone(), clock_at_start()),
        &offers,
    ));
    Main {
        config: config.clone(),
        keyring,
        writer,
        stored,
        source,
        intake,
    }
}

/// The folder beside the main volume, where the main server's own folders live.
fn volume_root(config: &BlobstoreConfig) -> PathBuf {
    let volume = config.blob_root.as_deref().expect("blob root");
    Path::new(volume)
        .parent()
        .expect("main folder")
        .to_path_buf()
}

fn config(
    volume: &Path,
    key_file: &Path,
    ring: Option<String>,
    current: Option<u64>,
) -> BlobstoreConfig {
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
        master_key_current: current,
    }
}

/// A new active account, inserted as the schema owner.
pub async fn account(db: &TestDb) -> Uuid {
    let id = Uuid::new_v4();
    let mut conn = db.conn_as(MIGRATOR).await;
    sqlx::query(
        "INSERT INTO accounts (id, state, created_at, display_name, role) \
         VALUES ($1, 'active', 'epoch'::timestamptz + $2::bigint * interval '1 microsecond', 'Fixture', 'user')",
    )
    .bind(id)
    .bind(START.as_unix_micros())
    .execute(&mut conn)
    .await
    .expect("insert account");
    conn.close().await.expect("close owner connection");
    id
}
