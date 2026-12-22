//! The program on a computer that lends disk space (AZ-4743): `sunnycloud storage-machine run`. It starts every
//! exchange with the main server itself, keeps the encrypted files it is told to keep, proves them when asked,
//! sends one back when the main server lost its own, and erases what it is ordered to erase. It has no key and no database, and it cannot read what it keeps.
//!
//! It erases only on an order. A refusal, an error or an unknown token never erases anything.

mod channel;
mod config;
mod link;
mod offer;
mod pass;
mod store;
mod wire;

pub use channel::ReadingChannel;
pub use config::LenderConfig;
pub use link::{HttpLenderLink, JoinError, LenderLink};
pub use pass::{Ended, Lender, LenderError, LenderSettings};
pub use store::{LentStore, StoreError};
