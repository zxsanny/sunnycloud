//! Blobstore (component 04): encrypted blob files, their rows, the GC queue, scrub and the master key.
//!
//! This crate holds the typed configuration section, the conversions of I/O, database and cipher failures
//! into the `BlobError` and `KeyError` of `contracts`, and the blob file format: path, header, layout
//! arithmetic, the per-blob data key and the per-chunk sealing, the group-commit `fdatasync` barrier, and the master
//! keyring (key check, data-key wrap), and the `BlobWriter` port, the blob rows (`BlobRegistry`, `BlobCatalog`) the GC queue writer (`GcQueue`) and the GC sweeper (`GcSweeper`) the orphan sweeper (`OrphanSweeper`) and the scrubber (`BlobScrubber`, `ScrubJanitor`). The reader (`FileBlobReader`) is the only decrypt path; the stored-form port (`FileStoredBlobs`) hands out, checks and installs files as stored, through the reader's chunk verification. The maintenance ports close the crate: rewrap (`MasterKeyring::rewrap_batch`), the `.epoch` marker (`FileEpochMarker`), the missing-blob inventory (`BlobInventory`), the volume health probe (`BlobHealth`, `BlobHealthContributor`) and the blobstore `DoctorCheck`s. The
//! schema is `src/migrations/*_create_blob_tables.*.sql`.

mod activity;
mod barrier;
mod catalog;
mod chunk;
mod config;
mod data_key;
mod doctor;
mod epoch;
mod error;
mod format_error;
mod gc_queue;
mod gc_sweeper;
mod header;
mod health;
mod inventory;
mod keyring;
mod layout;
mod metrics;
mod moved;
mod orphan_sweeper;
mod path;
mod reader;
mod registry;
mod scrub;
mod shared_space;
mod space_limits;
mod stored;
mod volume_facts;
mod volume_file;
mod writer;

pub use activity::{ActivityGauge, ActivityGuard};
pub use barrier::SyncBarrier;
#[cfg(feature = "sync-hook")]
pub use barrier::{SyncHook, SyncRecord};
pub use catalog::BlobCatalog;
pub use chunk::ChunkCipher;
pub use config::BlobstoreConfig;
pub use data_key::{DATA_KEY_LEN, DataKey};
pub use doctor::{RetentionCheck, VolumeCheck};
pub use epoch::FileEpochMarker;
pub use error::{
    BlobFault, BlobIds, KEY_OPERATOR_TEXT, blob_error_from_chunk, blob_error_from_db,
    blob_error_from_io, blob_error_from_unwrap, key_error_from_cipher, key_error_from_db,
    key_error_from_io, operator_message,
};
pub use format_error::FormatError;
pub use gc_queue::GcQueue;
#[cfg(feature = "sync-hook")]
pub use gc_sweeper::{GcHook, GcHookPoint, GcHookStop};
pub use gc_sweeper::{GcStats, GcSweeper};
pub use header::{FORMAT_VERSION, HEADER_LEN, Header, NONCE_PREFIX_LEN, NoncePrefix};
pub use health::{BlobHealth, BlobHealthContributor, BlobHealthState};
pub use inventory::{BlobInventory, MissingPage};
pub use keyring::{KeyDoctorCheck, MasterKeyring};
pub use layout::{BlobLayout, CHUNK_SIZE, COUNTER_LIMIT, RangeSpan, SEALED_CHUNK_LEN, TAG_LEN};
pub use metrics::BlobMetrics;
pub use moved::MovedOutFiles;
#[cfg(feature = "sync-hook")]
pub use orphan_sweeper::{OrphanHook, OrphanHookPoint};
pub use orphan_sweeper::{OrphanStats, OrphanSweeper};
pub use path::{blob_path, parse_blob_id};
pub use reader::FileBlobReader;
#[cfg(feature = "sync-hook")]
pub use reader::ReadProbe;
pub use registry::BlobRegistry;
pub use scrub::{BlobScrubber, ScrubCycle, ScrubJanitor, ScrubMetrics};
#[cfg(feature = "sync-hook")]
pub use scrub::{ScrubHook, ScrubPoint};
pub use shared_space::{BlobVolumeSpace, SharedBlobSpace};
pub use space_limits::PgSpaceLimits;
pub use stored::FileStoredBlobs;
pub use writer::FileBlobWriter;
