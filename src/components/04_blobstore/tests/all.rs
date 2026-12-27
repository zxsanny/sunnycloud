//! Every integration test of this crate in one program: one link instead of 23. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

#[path = "barrier/main.rs"]
mod barrier;
#[path = "blob_logs/main.rs"]
mod blob_logs;
#[path = "blobstore/main.rs"]
mod blobstore;
#[path = "format/main.rs"]
mod format;
#[path = "gc_sweeper/main.rs"]
mod gc_sweeper;
#[path = "gc_sweeper_logs/main.rs"]
mod gc_sweeper_logs;
#[path = "keyring/main.rs"]
mod keyring;
#[path = "keyring_logs/main.rs"]
mod keyring_logs;
#[path = "maintenance/main.rs"]
mod maintenance;
#[path = "maintenance_logs/main.rs"]
mod maintenance_logs;
#[path = "metrics/main.rs"]
mod metrics;
#[path = "orphan_sweeper/main.rs"]
mod orphan_sweeper;
#[path = "orphan_sweeper_logs/main.rs"]
mod orphan_sweeper_logs;
#[path = "reader/main.rs"]
mod reader;
#[path = "reader_gib/main.rs"]
mod reader_gib;
#[path = "rows/main.rs"]
mod rows;
#[path = "scrub/main.rs"]
mod scrub;
#[path = "scrub_logs/main.rs"]
mod scrub_logs;
#[path = "security/main.rs"]
mod security;
#[path = "stored/main.rs"]
mod stored;
#[path = "transfer_logs/main.rs"]
mod transfer_logs;
#[path = "writer/main.rs"]
mod writer;
#[path = "writer_floor/main.rs"]
mod writer_floor;
