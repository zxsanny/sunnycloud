//! Copy (AZ-4513, D22): the main server's `CopySource` ([`MainCopySource`]) and the data server's copy engine
//! ([`CopyEngine`]), which pulls a verified copy of every stored file over a [`CopyLink`] and keeps cut transfers in an
//! owner-only staging folder. Repair (AZ-4515): the main server's [`MainRepairIntake`] and the engine's repair step and
//! self-check. Statements: `source_repo.rs` (main server), `record_repo.rs` (data server, read only).

mod engine;
mod intake;
mod link;
mod record_repo;
mod repair;
mod self_check;
pub(crate) mod send;
mod settings;
mod source;
mod source_repo;
mod staging;
mod tally;
mod transfer;
mod walk;

pub use engine::{CopyEngine, CopyPorts};
pub use intake::MainRepairIntake;
pub use link::{CopyLink, LinkError, SpaceGauge, StoredSpace};
pub use settings::{CopySettings, MAX_RANGE_SIZE};
pub use source::{MAX_WANTED_PAGE, MainCopySource};
pub use tally::CopyTally;
