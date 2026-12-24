//! Tree (component 02): folders, files and their revisions. This crate holds the typed configuration section,
//! the typed errors with their conversion through `sc_error`, the retry-once rule for a transaction the
//! database aborts, the folder create, rename, move and delete operations and `TreeCommit::publish` with its
//! conflict outcomes and the path and device queries (`TreeService`, `TreeCommit` on `PgTreeService`), the node,
//! listing and revision reads with the thumbnail states of a listing page and the live usage sum (`TreeReader`,
//! `LiveUsageSource` on `PgTreeReader`), the account lifecycle hook with the blob owner cleanup
//! (`PgTreeLifecycle`), the folder cascade and tombstone purge (`PgTreeMaintenance`) with their janitors
//! (`TreeJanitor`), the operator restore of a revision, the user trash and the version history (`PgTreeRestore`), and the same reads and folder changes for a
//! member of a share, kept inside the shared item (`SharedTree` on `PgSharedTree`, ADR-020); every change of a file's
//! current revision applies its usage delta and queues the blob it unreferences in its own transaction.
//! The schema is `src/migrations/*_create_tree_tables.*.sql`.

mod config;
mod conflict;
mod conflict_repo;
mod erase;
mod error;
mod folder_watch;
mod janitor;
mod lifecycle;
mod lifecycle_repo;
mod maintenance;
mod maintenance_repo;
mod node_repo;
mod publish;
mod publish_file;
mod publish_repo;
mod publish_usage;
mod reader;
mod reader_repo;
mod reader_revisions;
mod reader_thumbs;
mod restore;
mod restore_repo;
mod retry;
mod revision_repo;
mod service;
mod service_queries;
mod shared;
mod shared_repo;
mod trash;
mod trash_repo;
mod vault_form;
mod vault_root;
mod versions;
mod versions_repo;

pub use config::{DEFAULT_MAINTENANCE_INTERVAL, DEFAULT_PURGE_BATCH_SIZE, TreeConfig};
pub use error::TreeError;
pub use janitor::TreeJanitor;
pub use lifecycle::PgTreeLifecycle;
pub use maintenance::PgTreeMaintenance;
pub use reader::PgTreeReader;
#[doc(hidden)]
pub use reader_repo::LISTING_PAGE_SQL;
pub use reader_revisions::MAX_LOOKUP_HASHES;
pub use restore::{PgTreeRestore, RESTORED_FOLDER};
pub use retry::{TxFailure, run_retrying};
#[doc(hidden)]
pub use revision_repo::{DEVICE_REVISIONS_SQL, LOOKUP_REVISIONS_SQL};
pub use service::PgTreeService;
pub use service_queries::MAX_REVISION_PAGE;
pub use shared::PgSharedTree;
