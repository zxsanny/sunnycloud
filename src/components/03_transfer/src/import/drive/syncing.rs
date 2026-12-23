//! The sync part of the Google Drive import job (AZ-4724, contract `google_drive_import.md` rule 8): a syncing run
//! reads Drive's change list from its token (the claim renewed after each page) and turns it into steps
//! (`super::sync`). New folders are created and moves followed here; the files to copy are added to the run's
//! stored plan, which puts it back to running, and the token read up to is kept with them. A token Google refuses,
//! or a folder new to the run, plans the run again, which copies only what is new or changed.

use std::collections::HashMap;
use std::sync::Arc;

use contracts::{
    DriveRunFailure, DriveRunState, ExistingFile, ImportError, NodeKind, NodeSelector, NodeState,
    SkipReason, SourceEntry, SourceKind, TreeReaderError, TreeServiceError,
};
use sc_names::{NameKey, name_key, validate_name};
use sc_observability::log_warn;
use uuid::Uuid;

use super::ceiling::Gathered;
use super::changes::{DriveChange, NextChanges};
use super::file_repo::{self, PlanRow};
use super::google::GoogleError;
use super::job::{DriveImportJob, Stop, google_stop, import_stop};
use super::plan::{Copied, same_drive_file};
use super::run_repo::{self, RunRow};
use super::skip_text;
use super::sync::{MapFolder, Move, SyncCopy, change_id, sync_steps};
use super::sync_repo;

/// What reading the change list came to.
enum Read {
    /// The changes since the run's token, and the token after them.
    Changes(Vec<DriveChange>, String),
    /// Google refused the list, or it is longer than one read takes: the run is planned again.
    Replan,
}

impl DriveImportJob {
    /// One read of the change list and its steps. Google busy (or 01's token) waits the sync interval, so a run
    /// does not ask a busy Google every cycle.
    pub(super) async fn sync(&self, run: &RunRow) -> Stop {
        match self.try_sync(run).await {
            Ok(()) => Stop::Settled,
            Err(Stop::Later) => {
                let due = self.sync_due();
                let later = self
                    .in_account(run.account_id, async |tx| {
                        run_repo::sync_later(tx, run.id, due).await
                    })
                    .await;
                later.err().unwrap_or(Stop::Settled)
            }
            Err(stop) => stop,
        }
    }

    async fn try_sync(&self, run: &RunRow) -> Result<(), Stop> {
        let account = run.account_id;
        let Some(from) = run.change_token.clone() else {
            return Err(Stop::Fault(
                "a syncing google drive run has no change token".into(),
            ));
        };
        let (changes, next) = match self.read_changes(run, from).await? {
            Read::Changes(changes, next) => (changes, next),
            Read::Replan => {
                return self
                    .in_account(account, async |tx| run_repo::replan(tx, run.id).await)
                    .await;
            }
        };
        // Nothing changed (most reads): no map or copies to load.
        let (mut map, copies) = if changes.is_empty() {
            (HashMap::new(), HashMap::new())
        } else {
            let ids: Vec<&str> = changes.iter().map(change_id).collect();
            self.in_account(account, async |tx| {
                let map = sync_repo::map(tx, run.id).await?;
                let copies = file_repo::copies_of(tx, account, &ids).await?;
                Ok((map, copies))
            })
            .await?
        };
        let plan = sync_steps(&changes, &map, &copies);
        let mut places: Vec<(String, MapFolder)> = plan
            .folder_places
            .iter()
            .map(|place| {
                let folder = MapFolder {
                    node: None,
                    parent: place.parent.clone(),
                    name: place.name.clone(),
                };
                (place.id.clone(), folder)
            })
            .collect();
        for folder in &plan.new_folders {
            let parent = folder
                .parent
                .as_ref()
                .and_then(|parent| map.get(parent))
                .and_then(|parent| parent.node);
            let Some(parent) = parent else {
                continue;
            };
            match self
                .folders
                .folder(account, parent, &folder.name, &folder.name)
                .await
            {
                Ok(node) => {
                    let row = MapFolder {
                        node: Some(node),
                        parent: folder.parent.clone(),
                        name: folder.name.clone(),
                    };
                    map.insert(folder.id.clone(), row.clone());
                    places.push((folder.id.clone(), row));
                }
                // A file of this name is in its place: the new plan skips the folder.
                Err(ImportError::TreeChanged(_)) => {}
                Err(error) => return Err(import_stop(error)),
            }
        }
        for step in &plan.moves {
            self.follow(account, step, &map).await?;
        }
        let rows = if plan.replan {
            Vec::new()
        } else {
            self.rows(account, &plan.copies, &map, &copies).await?
        };
        let due = self.sync_due();
        self.in_account(account, async |tx| {
            let locked = run_repo::by_id(tx, run.id, true).await?;
            sync_repo::upsert(tx, run.id, account, &places).await?;
            sync_repo::copy_places(tx, account, &plan.file_places).await?;
            // Turned off or cancelled meanwhile: the moves stand, nothing is added and the token stays.
            if locked.map(|row| row.state) != Some(DriveRunState::Syncing) {
                return Ok(());
            }
            if plan.replan {
                return run_repo::replan(tx, run.id).await;
            }
            run_repo::synced(tx, run.id, &next, due).await?;
            if !rows.is_empty() {
                sync_repo::queue(tx, run.id, account, &rows).await?;
            }
            Ok(())
        })
        .await
    }

    async fn read_changes(&self, run: &RunRow, from: String) -> Result<Read, Stop> {
        let account = run.account_id;
        let mut token = None;
        let source = Arc::clone(&self.source);
        let mut changes = Gathered::new();
        let mut page = from;
        loop {
            let asked = page.clone();
            let read = self
                .with_token(account, &mut token, |held| {
                    let source = Arc::clone(&source);
                    let asked = asked.clone();
                    async move {
                        let result = source.changes(&held, &asked).await;
                        (held, result)
                    }
                })
                .await?;
            let read = match read {
                Ok(read) => read,
                Err(error) => return token_refused(error).map(|()| Read::Replan),
            };
            let next = match &read.next {
                NextChanges::Page(next) => Some(next.as_str()),
                NextChanges::End(_) => None,
            };
            if changes.add(Some(&page), read.changes, next).is_err() {
                log_warn!(
                    "google drive import: the change list is too long, the run is planned again",
                    account_id = account
                );
                return Ok(Read::Replan);
            }
            let until = self.lease_end();
            self.in_account(account, async |tx| run_repo::renew(tx, run.id, until).await)
                .await?;
            match read.next {
                NextChanges::Page(next) => page = next,
                NextChanges::End(next) => {
                    return Ok(Read::Changes(changes.into_items(), next));
                }
            }
        }
    }

    /// Moves or renames a node here as Drive did. One the person deleted here, or a place taken or refused here, is
    /// left as it is.
    async fn follow(
        &self,
        account: Uuid,
        step: &Move,
        map: &HashMap<String, MapFolder>,
    ) -> Result<(), Stop> {
        let to = match &step.to {
            None => None,
            Some(folder) => match map.get(folder).and_then(|folder| folder.node) {
                Some(node) => Some(node),
                None => return Ok(()),
            },
        };
        let view = match self
            .folders
            .reader
            .get_node(account, NodeSelector::Id(step.node))
            .await
        {
            Ok(view) if view.state == NodeState::Live => view,
            Ok(_) | Err(TreeReaderError::NotFound) => return Ok(()),
            Err(error) => return Err(Stop::Fault(Box::new(error))),
        };
        let name = (view.name != step.name).then_some(step.name.as_str());
        let parent = to.filter(|to| view.parent_id != Some(*to));
        if name.is_none() && parent.is_none() {
            return Ok(());
        }
        match self
            .folders
            .tree
            .update_node(account, step.node, name, parent)
            .await
        {
            Ok(_) => Ok(()),
            Err(TreeServiceError::AccountNotActive) => {
                Err(Stop::Failed(DriveRunFailure::AccountNotActive))
            }
            Err(TreeServiceError::Unexpected(error)) => Err(Stop::Fault(error)),
            Err(error) => {
                log_warn!(
                    "google drive import: a move in google drive is not followed here",
                    account_id = account,
                    err = &error
                );
                Ok(())
            }
        }
    }

    /// The rows of the files to copy, as a plan makes them: the file at the place gets a new revision unless it is
    /// the same; a folder or a vault in the way, a name the tree refuses, or a second file of the same name in one
    /// folder, is a skipped row. A file whose folder the person deleted here is not copied: deletions here are theirs.
    async fn rows(
        &self,
        account: Uuid,
        copies: &[SyncCopy],
        map: &HashMap<String, MapFolder>,
        copied: &HashMap<String, Copied>,
    ) -> Result<Vec<PlanRow>, Stop> {
        let mut rows = Vec::with_capacity(copies.len());
        let mut live: HashMap<Uuid, bool> = HashMap::new();
        let mut seen: HashMap<(Uuid, NameKey), String> = HashMap::new();
        for copy in copies {
            let Some(parent_id) = map.get(&copy.folder).and_then(|folder| folder.node) else {
                continue;
            };
            if !self.live_folder(account, parent_id, &mut live).await? {
                continue;
            }
            let path = copy.path.join("/");
            let skipped = |reason: SkipReason| PlanRow::Skipped {
                path: path.clone(),
                reason: skip_text(&reason),
            };
            let key = match validate_name(&copy.name) {
                Ok(valid) => name_key(&valid),
                Err(error) => {
                    rows.push(skipped(SkipReason::RefusedName(error.to_string())));
                    continue;
                }
            };
            if let Some(first) = seen.get(&(parent_id, key.clone())) {
                rows.push(skipped(SkipReason::SameNameAs(first.clone())));
                continue;
            }
            seen.insert((parent_id, key), copy.name.clone());
            let entry = SourceEntry {
                path: copy.path.clone(),
                kind: SourceKind::File {
                    size: copy.size,
                    mtime: copy.file.modified,
                },
            };
            let replaces = match self.node_in(account, parent_id, &copy.name).await? {
                None => None,
                Some(node) if node.vault => {
                    rows.push(skipped(SkipReason::InVault));
                    continue;
                }
                Some(node) if node.kind == NodeKind::Folder => {
                    rows.push(skipped(SkipReason::FolderInTheWay));
                    continue;
                }
                Some(node)
                    if same_drive_file(&copy.file, copied.get(&copy.file.id), &entry, &node) =>
                {
                    continue;
                }
                Some(node) => node.revision.map(|revision_id| ExistingFile {
                    node_id: node.id,
                    revision_id,
                }),
            };
            rows.push(PlanRow::File {
                path,
                parent_id,
                drive_id: copy.file.id.clone(),
                export: copy.file.export,
                size: copy.size,
                mtime: copy.file.modified,
                md5: copy.file.md5.clone(),
                drive_size: copy.file.drive_size,
                replaces,
                drive_parent: copy.file.parent.clone(),
                drive_name: copy.file.name.clone(),
            });
        }
        Ok(rows)
    }
}

impl DriveImportJob {
    async fn live_folder(
        &self,
        account: Uuid,
        folder: Uuid,
        live: &mut HashMap<Uuid, bool>,
    ) -> Result<bool, Stop> {
        if let Some(known) = live.get(&folder) {
            return Ok(*known);
        }
        let found = match self
            .folders
            .reader
            .get_node(account, NodeSelector::Id(folder))
            .await
        {
            Ok(view) => view.state == NodeState::Live && view.kind == NodeKind::Folder,
            Err(TreeReaderError::NotFound) => false,
            Err(error) => return Err(Stop::Fault(Box::new(error))),
        };
        live.insert(folder, found);
        Ok(found)
    }
}

/// Google refused the change list (a token it no longer accepts, or an answer the server does not read): the run is
/// planned again, rather than read from the same token every minute. Google busy waits for the next cycle.
fn token_refused(error: GoogleError) -> Result<(), Stop> {
    match error {
        GoogleError::Refused(_) | GoogleError::NotFound | GoogleError::Unexpected(_) => {
            log_warn!(
                "google drive import: google refused the change list, the run is planned again",
                err = &error
            );
            Ok(())
        }
        other => Err(google_stop(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_token_google_refuses_plans_the_run_again_and_google_busy_waits() {
        // Arrange
        let refused = [
            GoogleError::Refused("Google answered 400".to_owned()),
            GoogleError::NotFound,
        ];

        // Act
        let outcomes: Vec<bool> = refused
            .into_iter()
            .map(|error| token_refused(error).is_ok())
            .collect();
        let busy = token_refused(GoogleError::Unavailable("google answered 429".into()));

        // Assert
        assert_eq!(outcomes, [true, true]);
        assert!(matches!(busy, Err(Stop::Later)));
    }
}
