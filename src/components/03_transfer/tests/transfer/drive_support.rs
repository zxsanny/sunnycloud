//! The Google Drive import (AZ-4723) on the rig: a fake Google (`DriveSource`) with a listing served two items a page,
//! the content of each file and a change list (AZ-4724) whose token is a position in it, a fake 01 (`DriveAccess`)
//! that is connected or not, and the service and job over the rig's uploads, its real tree and a real quota admin.
//! The progress announcements (AZ-4725) are recorded.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use contracts::{
    ByteStream, DriveAccess, DriveAccessToken, DriveConnectionError, DriveImportChoices,
    DriveImportNotifier, DriveImportProgress, DriveImportService, DriveImportSubscription,
    DriveRun, DriveRunState, Janitor, Principal, PrincipalKind, Role, async_trait,
};
use sc_clock::{Clock, ManualClock, Timestamp};
use sunnycloud_quota::{PgQuotaAdmin, QuotaConfig};
use sunnycloud_transfer::{
    DriveChange, DriveChangePage, DriveExport, DriveImportJob, DriveItem, DriveNextChanges,
    DriveSource, GoogleError, PgDriveImport, PgFolderImport, TransferConfig,
};
use tokio::sync::Semaphore;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::transfer::start_support::{GIB, Rig, transfer_config};

const ROOT: &str = "root-id";
const PAGE: usize = 2;
const BUDGET: Duration = Duration::from_secs(300);
const LEASE: Duration = Duration::from_secs(600);
/// `google_drive_sync_interval` in these tests.
pub const SYNC: Duration = Duration::from_secs(60);
/// `google_drive_progress_interval` in these tests.
pub const PROGRESS: Duration = Duration::from_secs(1);
const DOCUMENT: &str = "application/vnd.google-apps.document";
const FORM: &str = "application/vnd.google-apps.form";
const FOLDER: &str = "application/vnd.google-apps.folder";

/// Google's modification time of every listed item.
pub fn modified() -> Timestamp {
    Timestamp::from_unix_micros(1_765_000_000_000_000)
}

pub fn folder(id: &str, name: &str, parent: &str) -> DriveItem {
    item(id, name, FOLDER, parent, None, None)
}

/// A binary file; its `md5Checksum` is `md5`, its content is in [`FakeGoogle::contents`].
pub fn file(id: &str, name: &str, parent: &str, size: usize, md5: &str) -> DriveItem {
    item(
        id,
        name,
        "application/pdf",
        parent,
        Some(size as u64),
        Some(md5),
    )
}

/// A Google Doc, copied as `.docx`; Google counts `size` bytes for it.
pub fn doc(id: &str, name: &str, parent: &str, size: u64) -> DriveItem {
    item(id, name, DOCUMENT, parent, Some(size), None)
}

pub fn form(id: &str, name: &str, parent: &str) -> DriveItem {
    item(id, name, FORM, parent, None, None)
}

/// The content of a PDF of `size` bytes.
pub fn pdf(seed: &str, size: usize) -> Vec<u8> {
    let mut content = b"%PDF-1.7\n".to_vec();
    content.extend(seed.bytes().cycle().take(size - content.len()));
    content
}

fn item(
    id: &str,
    name: &str,
    mime_type: &str,
    parent: &str,
    size: Option<u64>,
    md5: Option<&str>,
) -> DriveItem {
    DriveItem {
        id: id.to_owned(),
        name: name.to_owned(),
        mime_type: mime_type.to_owned(),
        parent: Some(if parent.is_empty() { ROOT } else { parent }.to_owned()),
        size,
        md5: md5.map(str::to_owned),
        modified: modified(),
        owned_by_me: true,
        can_download: true,
    }
}

#[derive(Default)]
pub struct FakeGoogle {
    pub items: Mutex<Vec<DriveItem>>,
    pub contents: Mutex<HashMap<String, Vec<u8>>>,
    pub downloads: AtomicUsize,
    pub exports: AtomicUsize,
    /// Google answers the listing with a refusal (a 400, say).
    pub refuse_listing: AtomicBool,
    /// The first page of the listing alone holds this many items, when set (AZ-4756).
    pub crowded_page: AtomicUsize,
    /// The change list; a token is the position of the next change.
    pub changes: Mutex<Vec<DriveChange>>,
    pub change_reads: AtomicUsize,
    /// The picker's reads of one folder's subfolders (AZ-4731).
    pub folder_reads: AtomicUsize,
    /// Google refuses every change token (one it no longer accepts).
    pub refuse_changes: AtomicBool,
    /// Google is busy when the change list is read.
    pub busy_changes: AtomicBool,
    /// The downloads take these times on the rig's clock, one each in order, then none (AZ-4725: progress).
    pub download_times: Mutex<Option<(Arc<ManualClock>, Vec<Duration>)>>,
    /// Every download waits for a permit of its own, when set (AZ-4755: copies at once).
    pub gate: Mutex<Option<Arc<Semaphore>>>,
}

impl FakeGoogle {
    /// The person adds, changes, moves or renames `item` in Drive, with `content` for a file.
    pub fn edit(&self, item: DriveItem, content: Option<Vec<u8>>) {
        if let Some(content) = content {
            self.contents
                .lock()
                .expect("contents")
                .insert(item.id.clone(), content);
        }
        let mut items = self.items.lock().expect("items");
        items.retain(|listed| listed.id != item.id);
        items.push(item.clone());
        self.changes
            .lock()
            .expect("changes")
            .push(DriveChange::Now(item));
    }

    /// The person moves the item `id` to the trash.
    pub fn trash(&self, id: &str) {
        self.items
            .lock()
            .expect("items")
            .retain(|listed| listed.id != id);
        self.changes
            .lock()
            .expect("changes")
            .push(DriveChange::Gone(id.to_owned()));
    }

    fn content(&self, id: &str) -> Result<Vec<u8>, GoogleError> {
        self.contents
            .lock()
            .expect("contents")
            .get(id)
            .cloned()
            .ok_or(GoogleError::NotFound)
    }
}

#[async_trait]
impl DriveSource for FakeGoogle {
    async fn root_id(&self, _token: &DriveAccessToken) -> Result<String, GoogleError> {
        Ok(ROOT.to_owned())
    }

    async fn list_page(
        &self,
        _token: &DriveAccessToken,
        page: Option<&str>,
    ) -> Result<(Vec<DriveItem>, Option<String>), GoogleError> {
        if self.refuse_listing.load(Ordering::SeqCst) {
            return Err(GoogleError::Refused("Google answered 400".to_owned()));
        }
        let crowded = self.crowded_page.load(Ordering::SeqCst);
        if crowded > 0 {
            return Ok((vec![folder("", "", ""); crowded], None));
        }
        let items = self.items.lock().expect("items").clone();
        let start: usize = page.map_or(0, |page| page.parse().expect("a page token"));
        let end = (start + PAGE).min(items.len());
        let next = (end < items.len()).then(|| end.to_string());
        Ok((items[start..end].to_vec(), next))
    }

    async fn child_folders(
        &self,
        _token: &DriveAccessToken,
        parent: &str,
    ) -> Result<Vec<DriveItem>, GoogleError> {
        self.folder_reads.fetch_add(1, Ordering::SeqCst);
        let parent = if parent == "root" { ROOT } else { parent };
        Ok(self
            .items
            .lock()
            .expect("items")
            .iter()
            .filter(|item| item.parent.as_deref() == Some(parent) && item.mime_type == FOLDER)
            .cloned()
            .collect())
    }

    async fn media(&self, _token: &DriveAccessToken, id: &str) -> Result<ByteStream, GoogleError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        let gate = self.gate.lock().expect("gate").clone();
        if let Some(gate) = gate {
            gate.acquire().await.expect("an open gate").forget();
        }
        if let Some((clock, times)) = &mut *self.download_times.lock().expect("download times")
            && !times.is_empty()
        {
            clock.tick(times.remove(0));
        }
        let content = Bytes::from(self.content(id)?);
        // As the real download stream: a read after its end panics.
        Ok(Box::pin(futures_util::stream::unfold(
            Some(content),
            |content| async move { content.map(|content| (Ok(content), None)) },
        )))
    }

    async fn export(
        &self,
        _token: &DriveAccessToken,
        id: &str,
        _export: DriveExport,
    ) -> Result<Bytes, GoogleError> {
        self.exports.fetch_add(1, Ordering::SeqCst);
        Ok(Bytes::from(self.content(id)?))
    }

    async fn start_token(&self, _token: &DriveAccessToken) -> Result<String, GoogleError> {
        Ok(self.changes.lock().expect("changes").len().to_string())
    }

    async fn changes(
        &self,
        _token: &DriveAccessToken,
        page: &str,
    ) -> Result<DriveChangePage, GoogleError> {
        self.change_reads.fetch_add(1, Ordering::SeqCst);
        if self.refuse_changes.load(Ordering::SeqCst) {
            return Err(GoogleError::Refused("Google answered 400".to_owned()));
        }
        if self.busy_changes.load(Ordering::SeqCst) {
            return Err(GoogleError::Unavailable("google answered 503".into()));
        }
        let changes = self.changes.lock().expect("changes");
        let start: usize = page.parse().expect("a change token");
        let end = (start + PAGE).min(changes.len());
        let next = if end < changes.len() {
            DriveNextChanges::Page(end.to_string())
        } else {
            DriveNextChanges::End(end.to_string())
        };
        Ok(DriveChangePage {
            changes: changes[start..end].to_vec(),
            next,
        })
    }
}

/// 01's token, or `NotConnected` once the person disconnected.
pub struct FakeAccess {
    pub connected: AtomicBool,
}

#[async_trait]
impl DriveAccess for FakeAccess {
    async fn access_token(
        &self,
        _account_id: Uuid,
    ) -> Result<DriveAccessToken, DriveConnectionError> {
        if self.connected.load(Ordering::SeqCst) {
            Ok(DriveAccessToken(Zeroizing::new("token".to_owned())))
        } else {
            Err(DriveConnectionError::NotConnected)
        }
    }
}

/// Every progress announcement, in order; nothing subscribes here.
#[derive(Default)]
pub struct RecordedProgress {
    pub heard: Mutex<Vec<DriveImportProgress>>,
}

impl RecordedProgress {
    pub fn take(&self) -> Vec<DriveImportProgress> {
        std::mem::take(&mut *self.heard.lock().expect("heard"))
    }
}

impl DriveImportNotifier for RecordedProgress {
    fn notify(&self, progress: DriveImportProgress) {
        self.heard.lock().expect("heard").push(progress);
    }

    fn subscribe(&self) -> Box<dyn DriveImportSubscription> {
        unreachable!("the import tests read the record, never a subscription")
    }
}

pub struct DriveWorld {
    pub rig: Rig,
    pub google: Arc<FakeGoogle>,
    pub access: Arc<FakeAccess>,
    pub progress: Arc<RecordedProgress>,
    pub service: PgDriveImport,
    pub job: DriveImportJob,
    pub person: Principal,
}

impl DriveWorld {
    /// The rig's account, connected, with `items` in its Drive.
    pub async fn new(items: Vec<DriveItem>, contents: &[(&str, Vec<u8>)]) -> DriveWorld {
        let rig = Rig::new().await;
        let clock: Arc<dyn Clock> = rig.clock.clone();
        let quota = Arc::new(PgQuotaAdmin::new(
            rig.fixture.api.clone(),
            QuotaConfig {
                default_quota_bytes: Some(10 * GIB),
                sign_up_quota_bytes: 10 * GIB,
            },
        ));
        let folders = Arc::new(PgFolderImport::new(
            Arc::clone(&rig.service),
            rig.tree_reader(),
            rig.commit.tree_service(),
            quota,
            Arc::clone(&clock),
        ));
        let google = Arc::new(FakeGoogle::default());
        *google.items.lock().expect("items") = items;
        google.contents.lock().expect("contents").extend(
            contents
                .iter()
                .map(|(id, content)| ((*id).to_owned(), content.clone())),
        );
        let access = Arc::new(FakeAccess {
            connected: AtomicBool::new(true),
        });
        let progress = Arc::new(RecordedProgress::default());
        let service = PgDriveImport::new(
            rig.fixture.api.clone(),
            access.clone(),
            clock,
            progress.clone(),
            google.clone(),
        );
        let config = TransferConfig {
            google_drive_import_cycle_budget: BUDGET,
            google_drive_import_lease: LEASE,
            google_drive_sync_interval: SYNC,
            google_drive_progress_interval: PROGRESS,
            ..transfer_config()
        };
        let job = DriveImportJob::new(
            folders,
            access.clone(),
            google.clone(),
            progress.clone(),
            &config,
        );
        let person = Principal {
            account_id: rig.account,
            kind: PrincipalKind::Session,
            session_or_device_id: Uuid::new_v4(),
            role: Role::User,
            label: "test".to_owned(),
        };
        DriveWorld {
            rig,
            google,
            access,
            progress,
            service,
            job,
            person,
        }
    }

    /// The whole Drive into `target`, "Keep in sync" off.
    pub fn whole(target: &str) -> DriveImportChoices {
        DriveImportChoices {
            folders: Vec::new(),
            include_shared: false,
            target: target.to_owned(),
            keep_in_sync: false,
        }
    }

    /// A run a second after the last one, "Keep in sync" off.
    pub async fn start(&self, target: &str) -> DriveRun {
        self.start_with(DriveWorld::whole(target)).await
    }

    pub async fn start_with(&self, choices: DriveImportChoices) -> DriveRun {
        self.rig.clock.tick(Duration::from_secs(1));
        self.service
            .start(&self.person, choices)
            .await
            .expect("a started run")
    }

    /// The sync interval passes and the job reads the change list and copies what it found (at most `cycles`).
    pub async fn next_sync(&self, cycles: usize) -> DriveRun {
        self.rig.clock.tick(SYNC + Duration::from_secs(1));
        self.settle(cycles).await
    }

    /// One job cycle; the files it handled.
    pub async fn cycle(&self) -> u64 {
        self.job
            .run_cycle(self.rig.clock.now_utc())
            .await
            .expect("a cycle")
            .processed
    }

    pub async fn current(&self) -> DriveRun {
        self.service
            .current(&self.person)
            .await
            .expect("the current run")
            .expect("a run")
    }

    /// Cycles until the current run is no longer planning or running (at most `cycles`).
    pub async fn settle(&self, cycles: usize) -> DriveRun {
        for _ in 0..cycles {
            self.cycle().await;
            let run = self.current().await;
            if !matches!(run.state, DriveRunState::Planning | DriveRunState::Running) {
                return run;
            }
        }
        self.current().await
    }

    /// Downloads wait from now on until the returned gate lets them go.
    pub fn hold_downloads(&self) -> Arc<Semaphore> {
        let gate = Arc::new(Semaphore::new(0));
        *self.google.gate.lock().expect("gate") = Some(Arc::clone(&gate));
        gate
    }

    /// Waits until Google was asked for `count` downloads.
    pub async fn downloads_reach(&self, count: usize) {
        self.until("downloads", async || {
            self.google.downloads.load(Ordering::SeqCst) >= count
        })
        .await;
    }

    /// Lets one held download go at a time and waits until its file is counted, `count` files in all. A file that
    /// ends when an announcement is due (`announced`) is waited for until it was announced.
    pub async fn release_in_turn(&self, gate: &Semaphore, count: u64, announced: &[u64]) {
        for done in 1..=count {
            gate.add_permits(1);
            self.until("a copied file", async || {
                self.current().await.files_done >= done
            })
            .await;
            if announced.contains(&done) {
                self.until("an announcement", async || {
                    let heard = self.progress.heard.lock().expect("heard");
                    heard.iter().any(|progress| progress.files_done == done)
                })
                .await;
            }
        }
    }

    async fn until(&self, what: &str, reached: impl AsyncFn() -> bool) {
        for _ in 0..2000 {
            if reached().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{what}: not reached in 10 s");
    }

    /// The account's live files named `name`.
    pub async fn live_files(&self, name: &str) -> i64 {
        self.rig
            .count(&format!(
                "SELECT count(*) FROM nodes WHERE account_id = '{}' AND kind = 'file' AND name = '{name}' \
                 AND deleted_at IS NULL",
                self.rig.account
            ))
            .await
    }

    /// The revisions of the account's live file `name`.
    pub async fn revisions(&self, name: &str) -> i64 {
        self.rig
            .count(&format!(
                "SELECT count(*) FROM revisions r JOIN nodes n ON n.id = r.node_id \
                 WHERE n.account_id = '{}' AND n.name = '{name}' AND n.deleted_at IS NULL",
                self.rig.account
            ))
            .await
    }

    pub async fn rows(&self, table: &str) -> i64 {
        self.rig
            .count(&format!(
                "SELECT count(*) FROM {table} WHERE account_id = '{}'",
                self.rig.account
            ))
            .await
    }

    pub async fn finish(self) {
        let DriveWorld {
            rig, service, job, ..
        } = self;
        drop((service, job));
        rig.finish().await;
    }
}
