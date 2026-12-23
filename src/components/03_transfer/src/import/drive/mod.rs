//! The Google Drive import (AZ-4723, contract `google_drive_import.md`): Google's listing as entries of the folder
//! import's plan, the plan with Google's own test of an unchanged file, the stored runs, the job that plans and
//! copies them and keeps them in sync with Drive's change list (AZ-4724), and the service behind the routes.
//! Nothing is ever written to Google Drive.

mod ceiling;
mod changes;
mod copying;
pub(crate) mod file_repo;
mod folders;
mod google;
mod job;
pub(crate) mod listing;
pub(crate) mod plan;
mod planning;
mod progress;
mod run_repo;
mod service;
mod sync;
mod sync_repo;
mod syncing;

use std::sync::Arc;

use contracts::{DriveAccess, DriveImportNotifier, SkipReason};

pub use changes::{ChangePage, DriveChange, NextChanges};
pub use google::{DriveSource, GoogleError, SetupError as DriveSetupError};
pub use job::DriveImportJob;
pub use listing::{DriveItem, Export};
pub use service::PgDriveImport;

use super::PgFolderImport;
use crate::config::TransferConfig;

/// The service and the job of the Google Drive import, over the folder import's plan and write and 01's tokens;
/// both announce a run's progress through `progress` (AZ-4725). Fails only when the platform gives no usable CA for
/// the calls to Google.
pub fn google_drive_import(
    folders: Arc<PgFolderImport>,
    access: Arc<dyn DriveAccess>,
    progress: Arc<dyn DriveImportNotifier>,
    config: &TransferConfig,
) -> Result<(PgDriveImport, DriveImportJob), DriveSetupError> {
    let source = google::GoogleDrive::new()?;
    let service = PgDriveImport::new(
        folders.uploads.db.clone(),
        Arc::clone(&access),
        Arc::clone(&folders.clock),
        Arc::clone(&progress),
        Arc::clone(&source) as Arc<dyn DriveSource>,
    );
    let job = DriveImportJob::new(folders, access, source, progress, config);
    Ok((service, job))
}

/// The reason a person reads in the list of skipped files.
pub(crate) fn skip_text(reason: &SkipReason) -> String {
    match reason {
        SkipReason::Link => "a shortcut".to_owned(),
        SkipReason::Unreadable(why) => why.clone(),
        SkipReason::RefusedName(why) => format!("a name sunnycloud does not accept: {why}"),
        SkipReason::SameNameAs(other) => format!("the same name as `{other}` in its folder"),
        SkipReason::FileInTheWay => "a file of this name is where its folder would go".to_owned(),
        SkipReason::FolderInTheWay => "a folder of this name is where it would go".to_owned(),
        SkipReason::InVault => "in a vault".to_owned(),
        SkipReason::UnderSkippedFolder => "its folder was skipped".to_owned(),
        SkipReason::ChangedWhileReading => {
            "it changed or failed while it was copied; the next run tries again".to_owned()
        }
    }
}
