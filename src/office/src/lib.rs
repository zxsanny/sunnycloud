//! The Office process (ADR-009, contract `office_process.md`): it opens and writes the office files people edit, so that a
//! damaged or hostile one is never read by the server itself. One connection is one engine process of its own, without
//! network, files or credentials, and with a limit on its memory.

pub mod check;
mod config;
mod engine;
mod error;
mod excel;
mod family;
mod jail;
mod supervisor;
mod sys;

pub use config::OfficeConfig;
pub use engine::{Answer, Engine, Kind, kind_of, talk};
pub use error::OfficeError;
pub use jail::{enter as enter_jail, enter_built_in};
pub use supervisor::{bind, serve, try_engine};

/// Bytes a file may take unpacked. A larger one is refused before an engine reads it.
const MOST_UNPACKED: u64 = 256 << 20;

/// Bytes of memory one engine may take: about three times what the largest file takes unpacked.
const MEMORY: u64 = 768 << 20;
