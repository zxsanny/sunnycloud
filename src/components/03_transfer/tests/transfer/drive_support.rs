//! The Google Drive import (AZ-4723) on the rig: a fake Google (`DriveSource`) with a listing served two items a page
//! and the content of each file, a fake 01 (`DriveAccess`) that is connected or not, and the service and job over
//! the rig's uploads, its real tree and a real quota admin.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use contracts::{
    ByteStream, DriveAccess, DriveAccessToken, DriveConnectionError, DriveImportChoices,
    DriveImportService, DriveRun, DriveRunState, Janitor, Principal, PrincipalKind, Role,
    async_trait,
};
use sc_clock::{Clock, Timestamp};
use sunnycloud_quota::{PgQuotaAdmin, QuotaConfig};
use sunnycloud_transfer::{
    DriveExport, DriveImportJob, DriveItem, DriveSource, GoogleError, PgDriveImport, PgFolderImport,
};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::start_support::{GIB, Rig};

const ROOT: &str = "root-id";
const PAGE: usize = 2;
const BUDGET: Duration = Duration::from_secs(300);
const LEASE: Duration = Duration::from_secs(600);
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
}

impl FakeGoogle {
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
        let items = self.items.lock().expect("items").clone();
        let start: usize = page.map_or(0, |page| page.parse().expect("a page token"));
        let end = (start + PAGE).min(items.len());
        let next = (end < items.len()).then(|| end.to_string());
        Ok((items[start..end].to_vec(), next))
    }

    async fn media(&self, _token: &DriveAccessToken, id: &str) -> Result<ByteStream, GoogleError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        let content = Bytes::from(self.content(id)?);
        Ok(Box::pin(futures_util::stream::iter([Ok(content)])))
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

pub struct DriveWorld {
    pub rig: Rig,
    pub google: Arc<FakeGoogle>,
    pub access: Arc<FakeAccess>,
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
                default_quota_bytes: 10 * GIB,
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
        let service = PgDriveImport::new(rig.fixture.api.clone(), access.clone(), clock);
        let job = DriveImportJob::new(folders, access.clone(), google.clone(), BUDGET, LEASE);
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
            service,
            job,
            person,
        }
    }

    /// The whole Drive into `target`.
    pub fn whole(target: &str) -> DriveImportChoices {
        DriveImportChoices {
            folders: Vec::new(),
            include_shared: false,
            target: target.to_owned(),
        }
    }

    /// A run a second after the last one.
    pub async fn start(&self, target: &str) -> DriveRun {
        self.rig.clock.tick(Duration::from_secs(1));
        self.service
            .start(&self.person, DriveWorld::whole(target))
            .await
            .expect("a started run")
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
