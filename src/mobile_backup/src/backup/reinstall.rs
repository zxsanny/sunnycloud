//! The photos an earlier install of the app backed up (AC-46). The first run lists the device's camera folder before it
//! stores any asset; an asset whose content is in that listing is linked to its file and sends nothing. Only the
//! content decides: asset ids change when the phone rebuilds its photo database, and a photo can be edited while the
//! app is gone.

use sync_core::SyncError;
use sync_core_proto::{FileHash, PageToken};
use uuid::Uuid;

use super::Backup;
use crate::checkpoint::ServerFile;
use crate::outcome::RunError;

impl Backup {
    /// Stores the listing of the camera folder once per install. True when this run did it.
    pub(super) async fn list_server_files(&self) -> Result<bool, RunError> {
        if self.assets.server_is_listed()? {
            return Ok(false);
        }
        self.assets.begin_server_listing()?;
        if let Some(folder) = self.find_camera_folder().await? {
            let mut after: Option<PageToken> = None;
            loop {
                let page = self.api.list_children(folder, after.as_ref()).await?;
                self.assets.store_server_page(&page.items)?;
                after = page.next;
                if after.is_none() {
                    break;
                }
            }
        }
        self.assets.finish_server_listing()?;
        Ok(true)
    }

    /// The file this content already is on the server. A file of an older listing may be gone by now, and then the
    /// photo has to be uploaded, so the server is asked again.
    pub(super) async fn file_on_server(
        &self,
        hash: &FileHash,
        name: &str,
        listed_now: bool,
    ) -> Result<Option<ServerFile>, RunError> {
        let Some(mut file) = self.assets.server_file(hash, name)? else {
            return Ok(None);
        };
        if listed_now {
            return Ok(Some(file));
        }
        let live = self.live_files(hash).await?;
        loop {
            if live.contains(&file.node_id) {
                return Ok(Some(file));
            }
            self.assets.forget_server_file(file.node_id)?;
            match self.assets.server_file(hash, name)? {
                Some(next) => file = next,
                None => return Ok(None),
            }
        }
    }

    async fn live_files(&self, hash: &FileHash) -> Result<Vec<Uuid>, SyncError> {
        let found = self
            .api
            .lookup_revisions(std::slice::from_ref(hash))
            .await?;
        Ok(found.into_iter().map(|file| file.node_id).collect())
    }
}
