//! Finds local changes of one pair and reports each path once it has settled (14 §5 steps 1 to 3).
//!
//! Two sources feed one [`settler`]: the OS watcher ([`watcher`]), whose events are only hints, and a full scan
//! ([`scanner`]) at start, every rescan interval, after the computer slept ([`wake`]) and after a watcher
//! error. Excluded paths ([`rules`]) are dropped before anything else. What a settled path means (create,
//! edit, move, delete) is decided by the receiver, from disk.

mod front;
mod rejected;
mod rules;
mod scanner;
mod settler;
#[cfg(test)]
mod tests;
mod wake;
mod watcher;

pub use front::{Degraded, FrontSetup, FrontStatus, LocalChanges};
pub(crate) use rules::FINDER_SETTINGS;
pub use rules::{Rules, RulesInvalid};
pub use scanner::scan;
pub use settler::Observed;
pub use wake::notice_wakes;
