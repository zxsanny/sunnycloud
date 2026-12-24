//! 03 transfer: upload sessions, commit receipts and downloads. Depends on `contracts` and the helpers only.
//!
//! This crate holds the typed configuration section, the typed errors with their stable codes, the in-memory
//! progress table and [`PgUploadService`], which implements `UploadService` (`start_upload`, `put_block`,
//! `get_upload`, `abort_upload`, `stage_small`), `CommitService` (`commit_upload` with its `BlobCommitEffect` and
//! head sniffer, `commit_batch` with its receipt and staged-row effects) and `DownloadService`
//! (`open_revision_content`, `open_blob_content`), `ReservationSource`, the janitors `SessionReaper`,
//! `ReceiptJanitor` and `IdleFlush`, the account erase hook `PgTransferLifecycle`, and the vault file size limit
//! at upload start and commit (v1.2, `vault_limit`). [`PgSharedUploads`] runs the same uploads and commits for a
//! member of a share (v1.3, ADR-020). The schema is `src/migrations/*_create_transfer_tables.*.sql`,
//! `*_add_upload_session_commit.*.sql`, `*_add_upload_sender.*.sql` and `*_create_upload_session_pieces.*.sql`.

mod access;
mod batch;
mod batch_effect;
mod batch_response;
mod blocks;
mod caps;
mod checkpoint;
mod commit;
mod commit_effect;
mod config;
mod download;
mod error;
mod flush;
mod import;
mod janitor_repo;
mod janitors;
mod lifecycle;
mod link;
mod link_repo;
mod piece_repo;
mod progress;
mod put_block;
mod reaper;
mod receipt_repo;
mod resume;
mod service;
mod serving;
mod session_repo;
mod shared;
mod shortcut;
mod sniff;
mod stage;
mod upload;
mod upload_metrics;
mod vault_limit;

pub use checkpoint::CheckpointMark;
pub use config::TransferConfig;
pub use error::TransferError;
pub use import::{
    ChangePage as DriveChangePage, DriveChange, DriveImportJob, DriveItem, DriveSetupError,
    DriveSource, Export as DriveExport, GoogleError, NextChanges as DriveNextChanges,
    PgDriveImport, PgFolderImport, google_drive_import,
};
pub use janitors::{IdleFlush, ReceiptJanitor, SessionReaper};
pub use lifecycle::PgTransferLifecycle;
pub use link::{PgLinkUploads, PgUploadLinkSessions};
pub use progress::{
    BlockStart, Checkpoint, CheckpointError, Piece, ProgressError, ProgressTable, SessionInfo,
    SessionProgress, SharedProgress, Unsaved,
};
pub use sc_ids::BLOCK_SIZE;
pub use shared::PgSharedUploads;
pub use upload::{PgUploadService, StartFault, UploadPorts};
