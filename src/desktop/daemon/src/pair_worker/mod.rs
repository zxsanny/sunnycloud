//! Sends the local changes of one pair to the server (14 §5 steps 4 to 6).
//!
//! What a settled path means is decided from disk and index, never from an event ([`changes`]): a mapped path
//! that exists is an update of its node, also when an editor replaced the file. Content is compared by hash, so
//! the echo of the daemon's own download sends nothing ([`uploads`]). A known file or folder at a new path is a
//! move ([`moves`]). A path that is gone is a delete
//! candidate and passes the delete guard ([`deletes`]). Whatever does not get through stays in the index and
//! is tried again; a failure or a panic delays only this pair ([`worker`]).

mod changes;
mod deletes;
mod link;
mod moves;
mod outcome;
mod server;
#[cfg(test)]
pub(crate) mod tests;
mod uploads;
mod worker;

pub(crate) use changes::{Seen, look, split};
pub use link::{PairLink, Run};
pub use outcome::Stop;
pub use server::PairServer;
pub use worker::{PairWorker, WorkerInputs, WorkerSetup};
