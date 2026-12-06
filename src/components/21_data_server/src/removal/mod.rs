//! Removals (AZ-4514, D12, D13, D22, D23): the data server's [`RemovalKeeper`] removes a held copy only a configured
//! delay after it first saw the main server stop keeping the file, stops every removal on a mass deletion until the
//! admin releases it or keeps the files, and erases a deleted account's copies at once. Its bookkeeping is files on
//! the data server (`book.rs`, `owners.rs`), never the replica. Statements: `replica_repo.rs` (read only).

mod book;
mod erase;
mod keeper;
mod mark;
mod old_enrolments;
pub(crate) mod owners;
mod ports;
mod remove;
mod replica_repo;
mod settings;

pub use book::MassDeleteStop;
pub use keeper::{RemovalKeeper, RemovalPorts};
pub use old_enrolments::clear_old_enrolments;
pub use ports::{MainClockSkew, ReplicaLag};
pub use settings::{DELAY_FLOOR, RemovalSettings, RemovalSettingsError};
