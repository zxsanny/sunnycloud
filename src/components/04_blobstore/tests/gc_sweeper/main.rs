//! GC sweeper (AZ-3730): `GcSweeper` against a real PostgreSQL 18 and real files, with a recording
//! `BlobOwnerCleanup`. Time is the manual clock and the `now` handed to each cycle; no test sleeps or measures
//! wall time. Interleavings are driven by barriers in the sweeper's test hook.

use crate::rows::support as rows;

mod backlog;
mod crash;
mod lease;
mod race;
pub(crate) mod support;
