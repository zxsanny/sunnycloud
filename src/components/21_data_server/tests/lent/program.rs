//! The lending computer's program against the main server's own ports: the link is a direct call, everything else is
//! the real thing, the files on a real disk included.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use contracts::{
    ByteRange, ByteStream, CopyAnswer, LentCopies, LentCopyError, LentFile, LentSpace, LentWork,
    PieceOutcome, RepairIntake, RepairIntakeError, StorageLending, StorageMachineAuthenticator,
    StreamError, async_trait,
};
use futures_util::StreamExt;
use sunnycloud_data_server::{Ended, Lender, LenderLink, LenderSettings, LentStore, LinkError};
use tempfile::TempDir;
use uuid::Uuid;

use crate::lent::support::{DAY, Machine, Site, data};

const MIB: u64 = 1 << 20;
/// Far more than the program needs, on a busy machine too.
const DONE_WITHIN: Duration = Duration::from_secs(60);

struct DirectLink {
    site: Arc<Site>,
    token: String,
    /// The next body ends half way with an error.
    cut: AtomicBool,
    refuse: AtomicBool,
    opened: std::sync::Mutex<Vec<u64>>,
    /// Every file offered back, once each.
    offered: std::sync::Mutex<Vec<Uuid>>,
    /// How many times in a row the main server had nothing to do for the program.
    idle: AtomicUsize,
}

impl DirectLink {
    async fn machine(&self) -> Result<contracts::StorageMachineIdentity, LinkError> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(LinkError::Refused);
        }
        let caller = self.site.auth.authenticate(&self.token).await;
        caller.map_err(|_| LinkError::Refused)
    }
}

fn answer(error: LentCopyError) -> LinkError {
    match error {
        LentCopyError::NotAvailable => LinkError::NotAvailable,
        LentCopyError::RangeNotSatisfiable => LinkError::RangeNotSatisfiable,
        error => LinkError::Unexpected(Box::new(error)),
    }
}

#[async_trait]
impl LenderLink for DirectLink {
    async fn work(&self, space: LentSpace) -> Result<LentWork, LinkError> {
        let machine = self.machine().await?;
        let work = self
            .site
            .copies
            .work(machine, space)
            .await
            .map_err(answer)?;
        let nothing = matches!(&work, LentWork::Some { erase, fetch, questions, offer }
            if erase.is_empty() && fetch.is_empty() && questions.is_empty() && offer.is_empty());
        if nothing {
            self.idle.fetch_add(1, Ordering::SeqCst);
        } else {
            self.idle.store(0, Ordering::SeqCst);
        }
        Ok(work)
    }

    async fn open(&self, blob_id: Uuid, range: ByteRange) -> Result<ByteStream, LinkError> {
        let machine = self.machine().await?.id;
        self.opened.lock().expect("a lock").push(range.start);
        let mut body = self
            .site
            .copies
            .open(machine, blob_id, range)
            .await
            .map_err(answer)?;
        if !self.cut.swap(false, Ordering::SeqCst) {
            return Ok(body);
        }
        let mut bytes = Vec::new();
        while let Some(piece) = body.next().await {
            bytes.extend_from_slice(&piece.expect("stored bytes"));
        }
        bytes.truncate(3 * MIB as usize);
        let cut = StreamError::Source("cut".into());
        let pieces = vec![Ok(bytes.into()), Err(cut)];
        Ok(Box::pin(futures_util::stream::iter(pieces)))
    }

    async fn held(&self, files: &[LentFile]) -> Result<(), LinkError> {
        let machine = self.machine().await?.id;
        self.site.copies.held(machine, files).await.map_err(answer)
    }

    async fn lost(&self, ids: &[Uuid]) -> Result<(), LinkError> {
        let machine = self.machine().await?.id;
        self.site.copies.lost(machine, ids).await.map_err(answer)
    }

    async fn answer(&self, answers: &[CopyAnswer]) -> Result<(), LinkError> {
        let machine = self.machine().await?.id;
        self.site
            .copies
            .answer(machine, answers)
            .await
            .map_err(answer)
    }

    async fn erased(&self, ids: &[Uuid]) -> Result<(), LinkError> {
        let machine = self.machine().await?.id;
        self.site.copies.erased(machine, ids).await.map_err(answer)
    }

    async fn erased_everything(&self) -> Result<(), LinkError> {
        let machine = self.machine().await?;
        self.site
            .copies
            .erased_everything(machine)
            .await
            .map_err(answer)
    }

    async fn offer(
        &self,
        file: LentFile,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, LinkError> {
        let machine = self.machine().await?.id;
        {
            let mut offered = self.offered.lock().expect("a lock");
            if !offered.contains(&file.blob_id) {
                offered.push(file.blob_id);
            }
        }
        self.site
            .intake
            .offer_piece(machine, file.blob_id, file.stored_len, offset, body)
            .await
            .map_err(|error| match error {
                RepairIntakeError::NotEligible => LinkError::NotEligible,
                error => LinkError::Unexpected(Box::new(error)),
            })
    }
}

struct Computer {
    site: Arc<Site>,
    link: Arc<DirectLink>,
    machine: Machine,
    folder: TempDir,
    settings: LenderSettings,
}

impl Computer {
    async fn new() -> Computer {
        let site = Arc::new(Site::new().await);
        let machine = site.machine().await;
        let link = Arc::new(DirectLink {
            site: Arc::clone(&site),
            token: machine.token.clone(),
            cut: AtomicBool::new(false),
            refuse: AtomicBool::new(false),
            opened: std::sync::Mutex::default(),
            offered: std::sync::Mutex::default(),
            idle: AtomicUsize::new(0),
        });
        Computer {
            site,
            link,
            machine,
            folder: TempDir::new().expect("a folder"),
            settings: LenderSettings {
                limit: 1 << 30,
                free_floor: 0,
                pause: Duration::from_millis(20),
                check_rate: 1 << 30,
            },
        }
    }

    /// Starts the program over its folder, as after a restart, and lets it run until all its work is done.
    async fn run(&self) -> Ended {
        self.run_until_opened(0).await
    }

    /// Like `run`, and at least so many bodies were asked for since the start of the test.
    async fn run_until_opened(&self, bodies: usize) -> Ended {
        self.link.idle.store(0, Ordering::SeqCst);
        let done = async {
            // The second time in a row: what the program does after the first is over too.
            while self.link.idle.load(Ordering::SeqCst) < 2
                || self.link.opened.lock().expect("a lock").len() < bodies
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(DONE_WITHIN, self.start(done))
            .await
            .expect("the program ends its work")
    }

    /// For what must not happen: there is no end of work to wait for.
    async fn run_for_a_while(&self) -> Ended {
        self.start(tokio::time::sleep(Duration::from_millis(600)))
            .await
    }

    async fn start(&self, stop: impl Future<Output = ()>) -> Ended {
        let store = LentStore::open(self.folder.path()).expect("the folder opens");
        Lender::new(self.link.clone(), Arc::new(store), self.settings)
            .run(stop)
            .await
    }

    fn files(&self) -> Vec<LentFile> {
        LentStore::open(self.folder.path())
            .expect("the folder opens")
            .held()
    }

    fn path(&self, id: Uuid) -> std::path::PathBuf {
        let name = id.to_string();
        let shard = &name[name.len() - 2..];
        self.folder.path().join("files").join(shard).join(&name)
    }

    async fn finish(self) {
        drop(self.link);
        Arc::into_inner(self.site)
            .expect("the only holder")
            .finish()
            .await;
    }
}

fn is_empty(folder: &Path) -> bool {
    std::fs::read_dir(folder)
        .expect("a folder")
        .next()
        .is_none()
}

#[tokio::test]
async fn files_are_fetched_proven_and_erased_when_ordered() {
    // Arrange
    let computer = Computer::new().await;
    let site = computer.site.clone();
    let kept = site.env.committed(&data(1, 150_000)).await;
    let gone = site.env.committed(&data(2, 9)).await;
    site.step().await;

    // Act
    computer.run().await;
    site.step().await;
    let proven = site.proven(&computer.machine).await;
    site.collect(gone).await;
    site.step().await;
    site.env.clock.tick(31 * DAY);
    site.step().await;
    computer.run().await;

    // Assert
    assert_eq!(proven, 2);
    let left: Vec<Uuid> = computer.files().iter().map(|file| file.blob_id).collect();
    assert_eq!(left, [kept]);
    assert_eq!(site.rows(&computer.machine, "true").await, 1);
    drop(site);
    computer.finish().await;
}

#[tokio::test]
async fn a_cut_transfer_goes_on_where_it_stopped() {
    // Arrange
    let computer = Computer::new().await;
    let site = computer.site.clone();
    site.env.committed(&data(1, 5 * MIB as usize)).await;
    site.step().await;
    computer.link.cut.store(true, Ordering::SeqCst);

    // Act
    computer.run().await;

    // Assert
    let opened = computer.link.opened.lock().expect("a lock").clone();
    assert_eq!(opened, [0, 3 * MIB]);
    site.step().await;
    computer.run().await;
    site.step().await;
    assert_eq!(site.proven(&computer.machine).await, 1);
    drop(site);
    computer.finish().await;
}

#[tokio::test]
async fn a_damaged_copy_is_noticed_and_fetched_again() {
    // Arrange
    let computer = Computer::new().await;
    let site = computer.site.clone();
    let file = site.env.committed(&data(1, 150_000)).await;
    site.step().await;
    computer.run().await;
    let path = computer.path(file);
    let whole = std::fs::read(&path).expect("the copy");
    let mut damaged = whole.clone();
    damaged[70_000] ^= 1;
    std::fs::write(&path, damaged).expect("written");

    // Act
    computer.run_until_opened(2).await;

    // Assert
    assert_eq!(std::fs::read(&path).expect("the copy"), whole);
    drop(site);
    computer.finish().await;
}

#[tokio::test]
async fn nothing_is_fetched_past_the_limit_or_into_the_owners_free_space() {
    // Arrange
    let mut computer = Computer::new().await;
    let site = computer.site.clone();
    site.env.committed(&data(1, 150_000)).await;
    site.step().await;

    // Act
    computer.settings.limit = 100_000;
    computer.run_for_a_while().await;
    let over_the_limit = computer.files().len();
    computer.settings.limit = 1 << 30;
    computer.settings.free_floor = u64::MAX;
    computer.run_for_a_while().await;
    let into_the_floor = computer.files().len();

    // Assert
    assert_eq!((over_the_limit, into_the_floor), (0, 0));
    assert!(computer.link.opened.lock().expect("a lock").is_empty());
    drop(site);
    computer.finish().await;
}

#[tokio::test]
async fn a_refusal_erases_nothing_and_a_removal_erases_everything() {
    // Arrange
    let computer = Computer::new().await;
    let site = computer.site.clone();
    site.env.committed(&data(1, 150_000)).await;
    site.step().await;
    computer.run().await;

    // Act
    computer.link.refuse.store(true, Ordering::SeqCst);
    let refused = computer.run_for_a_while().await;
    let kept = computer.files().len();
    computer.link.refuse.store(false, Ordering::SeqCst);
    site.lending
        .remove_own(&computer.machine.owner, computer.machine.id)
        .await
        .expect("removed");
    let removed = computer.run().await;

    // Assert
    assert_eq!((refused, kept), (Ended::Stopped, 1));
    assert_eq!(removed, Ended::Removed);
    assert!(is_empty(&computer.folder.path().join("files")));
    assert!(
        site.auth
            .authenticate(&computer.machine.token)
            .await
            .is_err()
    );
    drop(site);
    computer.finish().await;
}

#[tokio::test]
async fn a_file_the_main_server_lost_comes_back_in_pieces_and_a_damaged_copy_is_never_sent() {
    // Arrange
    let computer = Computer::new().await;
    let site = computer.site.clone();
    let large = site.env.committed(&data(1, 9 * MIB as usize)).await;
    let rotten = site.env.committed(&data(2, 150_000)).await;
    site.step().await;
    computer.run().await;
    site.step().await;
    let proven = site.proven(&computer.machine).await;
    let whole = std::fs::read(site.main_file(large)).expect("stored file");
    std::fs::remove_file(site.main_file(large)).expect("lost");
    site.env.mark_unavailable(large).await;
    site.damage(rotten).await;
    let copy = computer.path(rotten);
    let mut bytes = std::fs::read(&copy).expect("the copy");
    bytes[70_000] ^= 1;
    std::fs::write(&copy, bytes).expect("written");

    // Act
    computer.run().await;

    // Assert
    assert_eq!(proven, 2);
    assert_eq!(
        std::fs::read(site.main_file(large)).expect("back in place"),
        whole
    );
    assert_eq!(*computer.link.offered.lock().expect("a lock"), [large]);
    assert_eq!(site.proven(&computer.machine).await, 1);
    drop(site);
    computer.finish().await;
}
