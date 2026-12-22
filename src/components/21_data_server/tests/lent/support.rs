//! A main server with files, people who lend, and computers that hold their copies in memory.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use contracts::{
    Actor, ByteRange, CopyAnswer, CopyQuestion, EpochAdmin, EpochAdminError, HeadReport, Janitor,
    LentCopies, LentCopyError, LentFile, LentSpace, LentWork, Marker, MarkerStatus, Principal,
    PrincipalKind, Role, StorageLending, StorageMachineAuthenticator, StorageMachineIdentity,
    async_trait,
};
use hmac::{Hmac, KeyInit, Mac};
use sc_clock::{Clock, Timestamp};
use sc_observability::{BuildInfo, Metrics};
use sha2::Sha256;
use sunnycloud_data_server::{
    LendingMetrics, LentCopyJanitor, MainLending, MainLentCopies, MainMachineAuthenticator,
    MainRepairIntake,
};
use uuid::Uuid;

pub use crate::copy_support::{Env, data};
use crate::link::read_all;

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

pub struct Site {
    pub env: Env,
    pub lending: Arc<MainLending>,
    pub auth: MainMachineAuthenticator,
    pub copies: MainLentCopies,
    pub janitor: LentCopyJanitor,
    pub intake: MainRepairIntake,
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
        Site {
            auth: MainMachineAuthenticator::new(env.api.clone(), env.clock.clone(), epoch.clone()),
            copies: MainLentCopies::new(
                env.api.clone(),
                env.clock.clone(),
                env.main.stored.clone(),
                env.audit(),
            ),
            janitor: LentCopyJanitor::new(
                env.api.clone(),
                env.clock.clone(),
                epoch,
                env.main.stored.clone(),
            ),
            intake: env.main.intake.for_lent(env.main.stored.clone()),
            lending,
            env,
        }
    }

    pub async fn person(&self) -> Principal {
        let account_id = crate::copy_support::account(&self.env.db).await;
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
        } = self;
        drop((lending, auth, copies, janitor, intake));
        env.finish().await;
    }
}

pub fn digest(key: &[u8; 32], bytes: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any key length");
    mac.update(bytes);
    mac.finalize().into_bytes().into()
}
