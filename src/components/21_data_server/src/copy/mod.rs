//! Copy (AZ-4513, D22): the main server's `CopySource` ([`MainCopySource`]) and the data server's copy engine
//! ([`CopyEngine`]), which pulls a verified copy of every stored file over a [`CopyLink`] and keeps cut transfers in an
//! owner-only staging folder. Statements: `source_repo.rs` (main server), `record_repo.rs` (data server, read only).

mod engine;
mod link;
mod record_repo;
mod settings;
mod source;
mod source_repo;
mod staging;
mod transfer;
mod walk;

pub use engine::{CopyEngine, CopyPorts};
pub use link::{CopyLink, LinkError, SpaceGauge, StoredSpace};
pub use settings::{CopySettings, MAX_RANGE_SIZE};
pub use source::{MAX_WANTED_PAGE, MainCopySource};
