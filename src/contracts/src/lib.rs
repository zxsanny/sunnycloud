//! Server-only port traits and their DTOs (ADR-015): every cross-component call goes through a trait here,
//! so no component crate imports another. Signatures only; the components implement them and `sunnycloud`
//! (12) wires them as `Arc<dyn Port>`.
//!
//! Contracts: `_docs/02_document/contracts/contracts/part1_registries_identity_admin_quota.md` (registries and
//! lifecycle, 01 identity, 07 admin, 07a quota) and `part2_tree_transfer_feed.md` (02 tree and the
//! `CommitEffect` protocol, 03 transfer, 05 sync feed, the blob data-plane value types) and
//! `part3_blob_share_media_vault.md` (04 blobstore, 06 sharing, 08 media jobs, 20 vault), and
//! `../21_data_server/` (21 data server, ADR-019).
//!
//! # Conventions
//!
//! - Every port is object safe and `Send + Sync`; methods are async unless marked sync. Implement a port with
//!   `#[contracts::async_trait]`.
//! - A method that joins the caller's transaction takes `tx: &mut DbTx`; every other method opens its own
//!   short transaction in the provider. A `DbTx` cannot be built outside `sc_db`:
//!
//! ```compile_fail,E0423
//! let _tx = sc_db::DbTx;
//! ```
//!
//! ```compile_fail,E0451
//! let _tx = sc_db::DbTx { depth: 0 };
//! ```
//!
//! - Each port has one error enum. Its typed variants are the contract's; `Unexpected` carries a tier-3 fault
//!   for the log. Providers convert these to `sc_error::BusinessError`; only 11 chooses an HTTP status.
//! - A DTO that carries a token prints a placeholder in `Debug` (NFT-SEC-16).

mod activity;
mod admin;
mod blob;
mod blobstore;
mod common;
mod data_server;
mod feed;
mod identity;
mod live_edit;
mod media;
mod quota;
mod registries;
mod sharing;
mod storage_machine;
mod transfer;
mod tree;
mod vault;

pub use async_trait::async_trait;

pub use activity::{
    ActivityEntry, ActivityKind, ActivityLog, ActivityPage, ActivityParty, ActivityQuery,
};
pub use admin::{
    AccountDeletionService, AccountService, AccountServiceError, AccountView, Actor, AdminError,
    AdminService, AdminUserPage, AdminUserView, DeletionAccepted, DeletionError, DevSeed,
    DevSeedError, HealthReport, IdentityView, TeamAdmin, TeamView,
};
pub use blob::{BlobRef, ByteRange, ByteStream, PlaintextStream, StreamError};
pub use blobstore::{
    BlobCatalog, BlobCatalogError, BlobError, BlobHandle, BlobInventory, BlobPlan, BlobReader,
    BlobRegistry, BlobRegistryError, BlobWriter, ByteRate, CopyCheck, Due, DurableToken,
    EpochMarker, EpochMarkerError, GcQueue, GcQueueError, GcReason, InstalledRing, InventoryError,
    KeyError, KeyTransferError, Keyring, KeyringTransfer, MainRoom, MasterKey, MasterKeyring,
    MovedFiles, OfferOutcome, RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret, RegisterState,
    ReinstateOutcome, ScrubError, ScrubMode, ScrubRun, ScrubStatus, ScrubSummary, Scrubber,
    SealContext, SealedRing, SealedSecret, SecretSealer, StepResult, StoredAnswer, StoredAnswers,
    StoredBlobs, StoredCheck, VolumeUsage, WrittenBlob, WrittenOrPlanned,
};
pub use common::{Fault, Page};
pub use data_server::{
    ActiveAlarm, AddedDataServer, AlarmCode, CheckInOutcome, Confirmed, CopySource,
    CopySourceError, CopyStatusItem, CopyStepSummary, DataServerAuthError, DataServerAuthenticator,
    DataServerEnrolment, DataServerIdentity, DataServerPublicKey, DataServerRun,
    DataServerRunError, DataServerState, DataServerStatusBoard, DataServerView, Enrolled,
    EnrolmentError, Holder, KeyDelivery, KeyDeliveryError, KeyGate, KeyRefresh, MAX_COPY_PIECE,
    PieceOutcome, RemovalStepSummary, RepairIntake, RepairIntakeError, RepairNeed, RepairOutcome,
    RepairPage, RepairStepSummary, ReplicationAccess, ReplicationAccessError, ReplicationLogin,
    ScramVerifier, SealedBundle, SelfCheckSummary, StatusBoardError, WantedBlob, WantedPage,
};
pub use feed::{
    ChangeFeed, ChangeFeedError, ChangeItem, ChangePage, Cursor, EpochAdmin, EpochAdminError,
    FeedHorizon, FeedHorizonError, FeedNotifier, FeedStamp, FeedStampError, FeedWake, HeadReport,
    Marker, MarkerStatus, ResyncReason, Seq, ThumbEvent, ThumbNotifier, ThumbSubscription,
    ThumbWake, TouchedNodes,
};
pub use identity::*;
pub use live_edit::{LiveAsk, LiveCaller, LiveEditing, LiveEnd, LiveSeat, LiveTell, SaveTrouble};
pub use media::{
    AcceptOutcome, ClaimedJob, DerivedBlob, DerivedError, DerivedKind, DerivedOpener,
    FailDisposition, FailResult, JobCount, JobKind, JobStatus, Lane, LeaseExtended, MediaAdmin,
    MediaAdminError, MediaStats, OutputMeta, RequeueFilter, SkipOutcome, ThumbState,
    ThumbnailStateError, ThumbnailStateSource, WorkerAuthError, WorkerAuthenticator,
    WorkerIdentity, WorkerInput, WorkerJobError, WorkerJobs, WorkerStatus,
};
pub use quota::{
    Drift, QuotaAdmin, QuotaAdminError, QuotaLedger, QuotaLedgerError, QuotaView, Reserved,
    ServerSpace, SharedSpace, SpaceLimit, SpaceLimits,
};
pub use registries::{
    AccountLifecycleHook, BlobCleanupError, BlobOwnerCleanup, CheckFuture, CycleStats, DoctorCheck,
    DoctorContext, DoctorTag, EraseProgress, Finding, FindingLevel, HealthContributor, HealthItem,
    HealthStatus, Janitor, JanitorError, LifecycleError, ReadinessCheck, ReadinessItem,
    ReadinessStatus,
};
pub use sharing::{
    AccessGrant, CreatedShare, Mail, Mailer, NodeShares, OpenUploads, PublicShareError,
    PublicShareService, ReceivedFile, ReceivedShare, ShareContent, ShareDerived, ShareEmail,
    ShareError, ShareGuard, ShareGuardError, ShareInfo, ShareMember, ShareOpen, ShareRole,
    ShareService, SharedScope, UploadAllowance, UploadLinkError, UploadLinkGuard, UploadLinkScope,
    UploadLinkSessions, UserShareError, UserShareService,
};
pub use storage_machine::{
    AddedStorageMachine, CopyAnswer, CopyQuestion, EraseStopError, ForeignFrame,
    JoinedStorageMachine, LendingError, LentChannel, LentChannels, LentCopies, LentCopyError,
    LentEraseStop, LentFile, LentPool, LentReadError, LentReader, LentSpace, LentTally, LentWork,
    MAX_LENT_PIECE, MAX_LENT_RANGE, MAX_LENT_REPORT, MAX_READING_FRAME, OwnLending, StorageLending,
    StorageMachineAuthError, StorageMachineAuthenticator, StorageMachineIdentity,
    StorageMachineState, StorageMachineView,
};
pub use transfer::{
    BatchCommit, BatchEntry, BatchEntryResult, BatchResult, BlockAck, CommitLinkBatch,
    CommitLinkUpload, CommitService, CommitServiceError, CommitUpload, Committed,
    DRIVE_PROGRESS_SKIPPED_MAX, Disposition, Download, DownloadError, DownloadOptions,
    DownloadService, DownloadStatus, DriveFolderEntry, DriveImportChoices, DriveImportError,
    DriveImportNotifier, DriveImportProgress, DriveImportService, DriveImportSubscription,
    DriveRun, DriveRunAction, DriveRunFailure, DriveRunState, DriveSkippedFile, EntryError,
    ExistingFile, FileOutcome, FolderImport, ImportError, ImportPlan, LinkBatchEntry,
    LinkUploadOutcome, LinkUploads, MAX_FINISH_BLOCKS, MAX_FINISH_BODY, PlannedFile, ReadyFile,
    ReservationError, ReservationSource, RevisionOrCurrent, SharedUploads, SkipReason, Skipped,
    SourceEntry, SourceKind, SourcePath, Staged, StartLinkUpload, StartUpload, StartUploadOutcome,
    Started, UploadError, UploadService, UploadState,
};
pub use tree::{
    Begin, BlobRevision, CommitActor, CommitEffect, EffectError, EntryFailure, EntryOutcome,
    EntryResult, ErasedNodesHook, FileVersion, FileVersions, FolderChanges, FolderWatch,
    FolderWatchError, ListingPage, LiveFile, LiveFileLookup, LiveUsageError, LiveUsageSource,
    MaintenanceError, NewRevision, NodeKind, NodeOrPath, NodeRef, NodeSelector, NodeState,
    NodeView, Placement, PublishEntry, PublishOutcome, PublishResult, PublishedEntry, RestoreError,
    RestoreOutcome, RevisionMatch, RevisionRef, RevisionView, SharedTree, StoredResponse, Target,
    TrashError, TrashItem, TrashPage, TrashRestored, TreeCommit, TreeCommitError, TreeMaintenance,
    TreeReader, TreeReaderError, TreeRestore, TreeService, TreeServiceError, TreeTrash,
    VaultRootError, VaultRoots, VersionCaller, VersionError, VersionPage,
};
pub use vault::{
    CreatedVault, ETag, SharedVaultHeader, VaultError, VaultHeader, VaultRef, VaultService,
};
