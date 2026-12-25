use std::sync::Arc;

use contracts::{
    AccountDeletionService, AccountService, ActivityLog, AdminService, Authenticator, ChangeFeed,
    CommitService, CopySource, DataServerAuthenticator, DataServerEnrolment, DataServerStatusBoard,
    DerivedOpener, DeviceGrantService, DownloadService, DriveConnectionService, DriveImportService,
    FileVersions, InviteService, KeyDelivery, LentChannels, LentCopies, LentEraseStop, LinkUploads,
    PeopleDirectory, PrincipalRevalidator, PublicShareService, ReadinessCheck, RepairIntake,
    SessionService, ShareService, SharedTree, SharedUploads, SignInService, StorageLending,
    StorageMachineAuthenticator, TeamAdmin, ThumbnailStateSource, TreeReader, TreeService,
    TreeTrash, UploadService, UserShareService, VaultService, WorkerAuthenticator, WorkerJobs,
};
use sc_clock::Clock;
use sc_observability::Metrics;
use tokio_util::sync::CancellationToken;

/// The ports of the data server routes (AZ-4516): the join exchange, the data server bearer check, the sealed key
/// bundle, the copy source and the repair intake, the status board, and the admin side of enrolment. Kept apart from [`ApiServices`] and
/// handed to the server with `HttpServer::with_data_servers`. 12 always wires them on the main server: the admin routes
/// and the join exchange must work before the first data server exists; only the data server role of a machine is
/// optional (AZ-4521). A server without them answers every one of these routes with the same 403, so no caller learns
/// anything.
pub struct DataServerServices {
    pub enrolment: Arc<dyn DataServerEnrolment>,
    pub authenticator: Arc<dyn DataServerAuthenticator>,
    pub key_delivery: Arc<dyn KeyDelivery>,
    pub copy_source: Arc<dyn CopySource>,
    pub repair_intake: Arc<dyn RepairIntake>,
    /// Whole-site status (AZ-4520): each data server's report and the admin's view.
    pub status_board: Arc<dyn DataServerStatusBoard>,
    /// `host:port` of the API's own database, the one address the replication tunnel connects to (AZ-4518): taken
    /// from the API's database URL by 12, never from a request.
    pub database_address: String,
    /// The release this main server runs, on the readiness route a data server's check compares with (AZ-4517).
    pub release: String,
}

/// The ports of the computers that lend disk space (AZ-4742): their token check, adding, joining and removing them,
/// their copies, and the stop after a mass deletion.
pub struct StorageMachineServices {
    pub authenticator: Arc<dyn StorageMachineAuthenticator>,
    pub lending: Arc<dyn StorageLending>,
    pub copies: Arc<dyn LentCopies>,
    pub erase_stop: Arc<dyn LentEraseStop>,
    /// Where the reading connections the computers open are kept (AZ-4748).
    pub channels: Arc<dyn LentChannels>,
    pub repair_intake: Arc<dyn RepairIntake>,
}

/// Everything 11 calls, built by 12. 11 constructs none of it.
pub struct ApiServices {
    pub authenticator: Arc<dyn Authenticator>,
    pub principal_revalidator: Arc<dyn PrincipalRevalidator>,
    pub sign_in: Arc<dyn SignInService>,
    pub sessions: Arc<dyn SessionService>,
    pub device_grants: Arc<dyn DeviceGrantService>,
    pub invites: Arc<dyn InviteService>,
    /// The Google Drive connection of the import (AZ-4722); `feature_off` without the Google client files.
    pub google_drive: Arc<dyn DriveConnectionService>,
    /// The Google Drive import's runs (AZ-4723): start, pause, resume, cancel and the current run.
    pub google_drive_import: Arc<dyn DriveImportService>,
    pub tree: Arc<dyn TreeService>,
    pub tree_reader: Arc<dyn TreeReader>,
    /// The user trash (ADR-008).
    pub trash: Arc<dyn TreeTrash>,
    /// The version history of a file (ADR-026).
    pub versions: Arc<dyn FileVersions>,
    pub uploads: Arc<dyn UploadService>,
    pub commits: Arc<dyn CommitService>,
    pub downloads: Arc<dyn DownloadService>,
    pub change_feed: Arc<dyn ChangeFeed>,
    pub shares: Arc<dyn ShareService>,
    pub public_shares: Arc<dyn PublicShareService>,
    /// Shares between users of this server, and the names to pick one from (ADR-020).
    pub user_shares: Arc<dyn UserShareService>,
    /// The tree as a member of such a share sees it.
    pub shared_tree: Arc<dyn SharedTree>,
    /// The uploads of a member into it.
    pub shared_uploads: Arc<dyn SharedUploads>,
    /// The uploads of a visitor through an upload link (ADR-027).
    pub link_uploads: Arc<dyn LinkUploads>,
    pub people: Arc<dyn PeopleDirectory>,
    pub admin: Arc<dyn AdminService>,
    /// The activity log on the admin page (AZ-4845).
    pub activity: Arc<dyn ActivityLog>,
    /// Teams on the admin page (ADR-022).
    pub teams: Arc<dyn TeamAdmin>,
    pub accounts: Arc<dyn AccountService>,
    pub account_deletion: Arc<dyn AccountDeletionService>,
    pub thumbnail_states: Arc<dyn ThumbnailStateSource>,
    pub derived: Arc<dyn DerivedOpener>,
    pub worker_auth: Arc<dyn WorkerAuthenticator>,
    pub worker_jobs: Arc<dyn WorkerJobs>,
    pub storage_machines: StorageMachineServices,
    /// Absent in v1.0 and v1.1 builds.
    pub vault: Option<Arc<dyn VaultService>>,
    /// The checks `/readyz` runs, registered by 12.
    pub readiness: Vec<Arc<dyn ReadinessCheck>>,
    /// The token 12 gives to 05's `ChangeFeed`: held reads return an empty page when it is cancelled. `run`
    /// cancels it after readiness has turned 503 and the listeners have stopped, so no other part of 12 should
    /// wait on it.
    pub feed_shutdown: CancellationToken,
    pub metrics: Arc<Metrics>,
    pub clock: Arc<dyn Clock>,
    /// The same clock as `clock`, kept as the concrete type the test-clock routes advance.
    #[cfg(feature = "test-clock")]
    pub offset_clock: Arc<sc_clock::OffsetClock>,
    /// The one-shot worker transfer hold of the test image (AZ-4381), shared by the worker routes and `:9091`.
    #[cfg(feature = "test-clock")]
    pub worker_hold: Arc<crate::test_hold::WorkerHold>,
}
