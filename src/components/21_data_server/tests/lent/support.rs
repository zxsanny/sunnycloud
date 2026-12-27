//! A main server with files, people who lend, and computers that hold their copies in memory.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use contracts::{
    Actor, BlobError, BlobRegistryError, ByteRange, CopyAnswer, CopyCheck, CopyQuestion,
    EpochAdmin, EpochAdminError, HeadReport, Janitor, LentCopies, LentCopyError, LentFile,
    LentSpace, LentWork, MainRoom, Marker, MarkerStatus, MovedFiles, Principal, PrincipalKind,
    Role, StorageLending, StorageMachineAuthenticator, StorageMachineIdentity, async_trait,
};
use hmac::{Hmac, KeyInit, Mac};
use sc_clock::{Clock, Timestamp};
use sc_db::DbTx;
use sc_observability::{BuildInfo, Metrics};
use sha2::Sha256;
use sunnycloud_blobstore::{BlobVolumeSpace, MovedOutFiles};
use sunnycloud_data_server::{
    LendingMetrics, LentCopyJanitor, LentReadingHub, MainLending, MainLentCopies, MainLentReader,
    MainMachineAuthenticator, MainRepairIntake,
};
use uuid::Uuid;

pub use crate::lent::copy_support::{Env, data};
use crate::lent::link::read_all;

pub const DAY: Duration = Duration::from_secs(24 * 3600);
pub const PLENTY: LentSpace = LentSpace {
    limit: 1 << 40,
    used: 0,
    free: 1 << 40,
};

pub struct Epoch(AtomicI64);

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

/// The real files, with a room the test sets and computers that hand out right pieces unless it says otherwise.
pub struct Disk {
    port: MovedOutFiles,
    pub room: Mutex<MainRoom>,
    pub checks: Mutex<HashMap<Uuid, CopyCheck>>,
    pub checked: Mutex<Vec<(Uuid, Uuid)>>,
    /// Every computer that joined, unless a test takes one out.
    pub connected: Mutex<Vec<Uuid>>,
    pub full: Mutex<bool>,
}

#[async_trait]
impl MovedFiles for Disk {
    async fn room(&self) -> Result<MainRoom, BlobError> {
        Ok(*self.room.lock().expect("a lock"))
    }

    async fn mark_in_tx(
        &self,
        tx: &mut DbTx,
        blob_id: Uuid,
        now: Timestamp,
    ) -> Result<bool, BlobRegistryError> {
        self.port.mark_in_tx(tx, blob_id, now).await
    }

    async fn drop_file(&self, blob_id: Uuid) -> Result<(), BlobError> {
        self.port.drop_file(blob_id).await
    }

    async fn check_copy(&self, blob_id: Uuid, machine_id: Uuid) -> Result<CopyCheck, BlobError> {
        self.checked
            .lock()
            .expect("a lock")
            .push((blob_id, machine_id));
        let checks = self.checks.lock().expect("a lock");
        Ok(checks.get(&machine_id).copied().unwrap_or(CopyCheck::Right))
    }

    async fn mark_absent(&self, ids: &[Uuid], now: Timestamp) -> Result<u64, BlobError> {
        self.port.mark_absent(ids, now).await
    }

    async fn fits_back(&self, _: u64) -> Result<bool, BlobError> {
        Ok(!*self.full.lock().expect("a lock"))
    }

    fn connected(&self) -> Vec<Uuid> {
        self.connected.lock().expect("a lock").clone()
    }

    async fn settle(&self) -> Result<u64, BlobError> {
        self.port.settle().await
    }
}

pub struct Site {
    pub env: Env,
    pub lending: Arc<MainLending>,
    pub auth: MainMachineAuthenticator,
    pub copies: MainLentCopies,
    pub janitor: LentCopyJanitor,
    pub intake: MainRepairIntake,
    pub epoch: Arc<Epoch>,
    pub disk: Arc<Disk>,
}

/// A member's computer.
pub struct Machine {
    pub owner: Principal,
    pub id: Uuid,
    pub token: String,
    pub files: HashMap<Uuid, Vec<u8>>,
}

pub struct Work {
    pub erase: Vec<Uuid>,
    pub fetch: Vec<LentFile>,
    pub questions: Vec<CopyQuestion>,
    pub offer: Vec<LentFile>,
}

impl Site {
    pub async fn new() -> Site {
        let env = Env::new().await;
        let epoch = Arc::new(Epoch(AtomicI64::new(1)));
        let metrics = Metrics::new(BuildInfo {
            version: "test",
            commit: "test",
            test_clock: true,
        })
        .expect("metrics");
        let metrics = Arc::new(LendingMetrics::register(&metrics).expect("lending metrics"));
        let lending = Arc::new(MainLending::new(
            env.api.clone(),
            env.audit(),
            env.clock.clone(),
            epoch.clone(),
            metrics,
        ));
        let space = Arc::new(BlobVolumeSpace::new(&env.main.config));
        let disk = Arc::new(Disk {
            port: env.main.stored.moved_files(env.api.clone(), space),
            room: Mutex::new(MainRoom {
                total: 100,
                free: 100,
            }),
            checks: Mutex::default(),
            checked: Mutex::default(),
            connected: Mutex::default(),
            full: Mutex::default(),
        });
        Site {
            auth: MainMachineAuthenticator::new(env.api.clone(), env.clock.clone(), epoch.clone()),
            copies: MainLentCopies::new(
                env.api.clone(),
                env.clock.clone(),
                epoch.clone(),
                (env.main.stored.clone(), disk.clone()),
                env.audit(),
            ),
            janitor: LentCopyJanitor::new(
                env.api.clone(),
                env.clock.clone(),
                epoch.clone(),
                env.main.stored.clone(),
                disk.clone(),
            ),
            epoch,
            intake: env
                .main
                .intake
                .for_lent(env.main.stored.clone(), disk.clone()),
            disk,
            lending,
            env,
        }
    }

    pub fn reader(&self, hub: Arc<LentReadingHub>) -> MainLentReader {
        MainLentReader::new(self.env.api.clone(), self.epoch.clone(), hub)
    }

    pub async fn person(&self) -> Principal {
        let account_id = crate::lent::copy_support::account(&self.env.db).await;
        self.lending
            .allow(&Actor::Operator, account_id, true)
            .await
            .expect("may lend");
        Principal {
            account_id,
            kind: PrincipalKind::Session,
            session_or_device_id: Uuid::new_v4(),
            role: Role::User,
            label: String::new(),
        }
    }

    /// A new computer of `owner` that has reported `space`.
    pub async fn machine_of(&self, owner: &Principal, space: LentSpace) -> Machine {
        let added = self.lending.add(owner, "nas").await.expect("add");
        let joined = self
            .lending
            .join(added.join_code.expose())
            .await
            .expect("join");
        let machine = Machine {
            owner: owner.clone(),
            id: joined.id,
            token: joined.token.expose().to_owned(),
            files: HashMap::new(),
        };
        self.disk.connected.lock().expect("a lock").push(machine.id);
        self.work_with(&machine, space).await;
        machine
    }

    pub async fn machine(&self) -> Machine {
        let owner = self.person().await;
        self.machine_of(&owner, PLENTY).await
    }

    pub async fn identity(&self, machine: &Machine) -> StorageMachineIdentity {
        self.auth
            .authenticate(&machine.token)
            .await
            .expect("let in")
    }

    pub async fn raw_work(&self, machine: &Machine, space: LentSpace) -> LentWork {
        let identity = self.identity(machine).await;
        self.copies.work(identity, space).await.expect("work")
    }

    pub async fn work_with(&self, machine: &Machine, space: LentSpace) -> Work {
        match self.raw_work(machine, space).await {
            LentWork::Some {
                erase,
                fetch,
                questions,
                offer,
            } => Work {
                erase,
                fetch,
                questions,
                offer,
            },
            LentWork::EraseEverything => panic!("the computer was not removed"),
        }
    }

    pub async fn work(&self, machine: &Machine) -> Work {
        self.work_with(machine, PLENTY).await
    }

    pub async fn step(&self) {
        let now = self.env.clock.now_utc();
        self.janitor.run_cycle(now).await.expect("step");
    }

    pub async fn fetch(&self, machine: &Machine, file: LentFile) -> Result<Vec<u8>, LentCopyError> {
        let range = ByteRange {
            start: 0,
            end: file.stored_len - 1,
        };
        let stream = self.copies.open(machine.id, file.blob_id, range).await?;
        Ok(read_all(stream).await)
    }

    /// Fetches everything offered, says so, and answers every question from the bytes it holds.
    pub async fn sync(&self, machine: &mut Machine) {
        for file in self.work(machine).await.fetch {
            let bytes = self.fetch(machine, file).await.expect("handed out");
            machine.files.insert(file.blob_id, bytes);
            self.copies
                .held(machine.id, &[file])
                .await
                .expect("held is kept");
        }
        self.answer(machine).await;
        self.step().await;
    }

    pub async fn answer(&self, machine: &Machine) {
        let answers: Vec<CopyAnswer> = self
            .work(machine)
            .await
            .questions
            .into_iter()
            .map(|question| CopyAnswer {
                question_id: question.id,
                digest: digest(&question.key, &machine.files[&question.blob_id]),
            })
            .collect();
        self.copies
            .answer(machine.id, &answers)
            .await
            .expect("answers are kept");
    }

    pub async fn copies_held(&self, machine: &Machine, file: LentFile) {
        let done = self.copies.held(machine.id, &[file]).await;
        done.expect("held is kept");
    }

    pub async fn copies_lost(&self, machine: &Machine, blob_id: Uuid) {
        let done = self.copies.lost(machine.id, &[blob_id]).await;
        done.expect("lost is kept");
    }

    pub async fn proven(&self, machine: &Machine) -> i64 {
        self.rows(machine, "proven_at IS NOT NULL").await
    }

    pub async fn rows(&self, machine: &Machine, condition: &str) -> i64 {
        self.env
            .db
            .admin_count(&format!(
                "SELECT count(*) FROM storage_copies WHERE machine_id = '{}' AND {condition}",
                machine.id
            ))
            .await
    }

    /// The main server collected the file: its row is gone.
    pub async fn collect(&self, blob_id: Uuid) {
        self.env
            .db
            .admin_exec(&format!("DELETE FROM blobs WHERE id = '{blob_id}'"))
            .await;
    }

    pub async fn finish(self) {
        let Site {
            env,
            lending,
            auth,
            copies,
            janitor,
            intake,
            epoch: _,
            disk,
        } = self;
        drop((disk, lending, auth, copies, janitor, intake));
        env.finish().await;
    }
}

pub fn digest(key: &[u8; 32], bytes: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any key length");
    mac.update(bytes);
    mac.finalize().into_bytes().into()
}
