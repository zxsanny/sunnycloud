//! `FolderImport` (AZ-4718, contract `folder_import.md`): reads the person's tree and space for the plan
//! ([`plan::plan_import`]), creates the missing folders, and writes each file through [`PgUploadService`]'s own
//! upload and commit with the device label "import", the source modification time and `import_hint`.

pub(crate) mod drive;
mod plan;
mod write;

pub use drive::{
    ChangePage, DriveChange, DriveImportJob, DriveItem, DriveSetupError, DriveSource, Export,
    GoogleError, NextChanges, PgDriveImport, google_drive_import,
};

use std::collections::HashMap;
use std::sync::Arc;

use contracts::{
    ByteStream, FileOutcome, FolderImport, ImportError, ImportPlan, NodeKind, NodeSelector,
    QuotaAdmin, QuotaAdminError, ReadyFile, SourceEntry, SourceKind, SourcePath, TreeReader,
    TreeReaderError, TreeService, TreeServiceError, async_trait,
};
use sc_clock::Clock;
use sc_names::split_path;
use uuid::Uuid;

use crate::upload::PgUploadService;
use plan::{ExistingNode, ExistingTree, Listing, Space, check_target, existing_child, plan_import};

const LISTING_PAGE: u32 = 1000;

pub struct PgFolderImport {
    uploads: Arc<PgUploadService>,
    reader: Arc<dyn TreeReader>,
    tree: Arc<dyn TreeService>,
    quota: Arc<dyn QuotaAdmin>,
    clock: Arc<dyn Clock>,
}

impl PgFolderImport {
    pub fn new(
        uploads: Arc<PgUploadService>,
        reader: Arc<dyn TreeReader>,
        tree: Arc<dyn TreeService>,
        quota: Arc<dyn QuotaAdmin>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        PgFolderImport {
            uploads,
            reader,
            tree,
            quota,
            clock,
        }
    }

    /// The target's levels that exist, from the top, and the id of the target when all of them do.
    async fn find_target(
        &self,
        account: Uuid,
        levels: &[String],
    ) -> Result<(Vec<ExistingNode>, Option<Uuid>), ImportError> {
        let mut parent = self
            .reader
            .root_node(account)
            .await
            .map_err(root_failure)?
            .id;
        let mut found = Vec::new();
        for name in levels {
            let Some(child) = self
                .reader
                .find_live_node(account, parent, name)
                .await
                .map_err(read_failure)?
            else {
                return Ok((found, None));
            };
            let view = self
                .reader
                .get_node(account, NodeSelector::Id(child.id))
                .await
                .map_err(read_failure)?;
            found.push(ExistingNode::from(&view));
            parent = child.id;
        }
        Ok((found, Some(parent)))
    }

    async fn listing(&self, account: Uuid, folder: Uuid) -> Result<Listing, ImportError> {
        let mut listing = Listing::new();
        let mut after: Option<String> = None;
        loop {
            let page = self
                .reader
                .list_children(account, folder, after.as_deref(), LISTING_PAGE)
                .await
                .map_err(read_failure)?;
            for view in &page.items {
                if let Ok(valid) = sc_names::validate_name(&view.name) {
                    listing.insert(sc_names::name_key(&valid), ExistingNode::from(view));
                }
            }
            match page.next {
                Some(next) => after = Some(next),
                None => return Ok(listing),
            }
        }
    }

    /// The listings of the target and of every existing folder the source's folders reach.
    async fn existing_tree(
        &self,
        account: Uuid,
        target: Option<Uuid>,
        entries: &[SourceEntry],
    ) -> Result<ExistingTree, ImportError> {
        let mut tree = ExistingTree::default();
        let Some(target) = target else {
            return Ok(tree);
        };
        tree.listings
            .insert(Vec::new(), self.listing(account, target).await?);
        for entry in entries
            .iter()
            .filter(|entry| entry.kind == SourceKind::Folder)
        {
            let Some((name, parent)) = entry.path.split_last() else {
                continue;
            };
            let folder = tree
                .listings
                .get(parent)
                .and_then(|listing| existing_child(listing, name))
                .filter(|node| node.kind == NodeKind::Folder && !node.vault)
                .map(|node| node.id);
            if let Some(folder) = folder {
                let listing = self.listing(account, folder).await?;
                tree.listings.insert(entry.path.clone(), listing);
            }
        }
        Ok(tree)
    }

    async fn space(&self, account: Uuid) -> Result<Space, ImportError> {
        let view = self
            .quota
            .view(account)
            .await
            .map_err(|error| match error {
                QuotaAdminError::NotFound => ImportError::AccountNotFound,
                other => ImportError::Unexpected(Box::new(other)),
            })?;
        Ok(Space {
            limit: view.effective_limit,
            // What running uploads hold is not free: `reserve` refuses it as well.
            used: view.used.saturating_add(view.reserved),
        })
    }

    /// The folder `name` under `parent`: the live one there, or a new one.
    async fn folder(
        &self,
        account: Uuid,
        parent: Uuid,
        name: &str,
        shown: &str,
    ) -> Result<Uuid, ImportError> {
        let existing = self
            .reader
            .find_live_node(account, parent, name)
            .await
            .map_err(read_failure)?;
        match existing {
            Some(node) if node.kind == NodeKind::Folder => Ok(node.id),
            Some(_) => Err(ImportError::TreeChanged(shown.to_owned())),
            None => match self.tree.create_folder(account, parent, name).await {
                Ok(view) => Ok(view.id),
                Err(TreeServiceError::AccountNotActive) => Err(ImportError::AccountNotActive),
                Err(
                    TreeServiceError::NameConflict
                    | TreeServiceError::ParentDeleted
                    | TreeServiceError::NotFound
                    | TreeServiceError::NotAFolder
                    | TreeServiceError::VaultBoundary
                    | TreeServiceError::VaultEntryNotEncrypted,
                ) => Err(ImportError::TreeChanged(shown.to_owned())),
                Err(other) => Err(ImportError::Unexpected(Box::new(other))),
            },
        }
    }
}

#[async_trait]
impl FolderImport for PgFolderImport {
    async fn plan(
        &self,
        account: Uuid,
        target: &str,
        entries: &[SourceEntry],
    ) -> Result<ImportPlan, ImportError> {
        let levels = target_levels(target)?;
        let (found, target_id) = self.find_target(account, &levels).await?;
        check_target(target, &found)?;
        let existing = self.existing_tree(account, target_id, entries).await?;
        let space = self.space(account).await?;
        plan_import(levels, entries, &existing, space)
    }

    async fn prepare(
        &self,
        account: Uuid,
        plan: &ImportPlan,
    ) -> Result<Vec<ReadyFile>, ImportError> {
        Ok(self.prepare_ids(account, plan).await?.0)
    }

    async fn import_file(
        &self,
        account: Uuid,
        file: &ReadyFile,
        body: ByteStream,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> Result<FileOutcome, ImportError> {
        write::import_file(
            &self.uploads,
            self.clock.as_ref(),
            account,
            file,
            body,
            progress,
        )
        .await
    }
}

impl PgFolderImport {
    /// [`FolderImport::prepare`], plus the id of each folder it created or found on the way (the target at the
    /// empty path); the Google Drive import keeps them in its folder map (AZ-4724).
    pub(crate) async fn prepare_ids(
        &self,
        account: Uuid,
        plan: &ImportPlan,
    ) -> Result<(Vec<ReadyFile>, HashMap<SourcePath, Uuid>), ImportError> {
        let mut target = self
            .reader
            .root_node(account)
            .await
            .map_err(root_failure)?
            .id;
        for name in &plan.target {
            target = self
                .folder(account, target, name, &plan.target.join("/"))
                .await?;
        }
        let mut ids: HashMap<SourcePath, Uuid> = HashMap::from([(Vec::new(), target)]);
        let parents = plan.folders.iter().cloned().chain(
            plan.files
                .iter()
                .filter_map(|file| file.path.split_last().map(|(_, parent)| parent.to_vec())),
        );
        for path in parents {
            self.resolve(account, &path, &mut ids).await?;
        }
        let mut ready = Vec::with_capacity(plan.files.len());
        for file in &plan.files {
            let parent = file
                .path
                .split_last()
                .map(|(_, parent)| parent)
                .unwrap_or(&[]);
            let parent_id = *ids
                .get(parent)
                .ok_or_else(|| ImportError::TreeChanged(parent.join("/")))?;
            ready.push(ReadyFile {
                path: file.path.clone(),
                parent_id,
                size: file.size,
                mtime: file.mtime,
                existing: file.existing,
            });
        }
        Ok((ready, ids))
    }

    /// The id of the folder at `path` below the target, each level found or created once.
    async fn resolve(
        &self,
        account: Uuid,
        path: &[String],
        ids: &mut HashMap<SourcePath, Uuid>,
    ) -> Result<Uuid, ImportError> {
        if let Some(id) = ids.get(path) {
            return Ok(*id);
        }
        let mut parent = ids.get(&Vec::new()).copied().unwrap_or_default();
        for depth in 1..=path.len() {
            let here = &path[..depth];
            if let Some(id) = ids.get(here) {
                parent = *id;
                continue;
            }
            let id = self
                .folder(account, parent, &here[depth - 1], &here.join("/"))
                .await?;
            ids.insert(here.to_vec(), id);
            parent = id;
        }
        Ok(parent)
    }
}

pub(crate) fn target_levels(target: &str) -> Result<Vec<String>, ImportError> {
    let trimmed = target.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    split_path(trimmed)
        .map(|names| names.iter().map(|name| name.as_str().to_owned()).collect())
        .map_err(|error| ImportError::TargetInvalid(target.to_owned(), error.to_string()))
}

fn read_failure(error: TreeReaderError) -> ImportError {
    ImportError::Unexpected(Box::new(error))
}

/// The root of an account that does not exist is not found.
fn root_failure(error: TreeReaderError) -> ImportError {
    match error {
        TreeReaderError::NotFound => ImportError::AccountNotFound,
        other => read_failure(other),
    }
}
