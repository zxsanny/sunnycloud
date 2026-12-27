//! Security suite ST-04-1..8 (AZ-3747) at the port boundary: the real writer, reader, keyring, catalog, queue,
//! sweepers and scrubber on real files and a real PostgreSQL 18 (`DATABASE_URL`, a superuser URL).
//!
//! ST-04-1 scans a plain blob root here.

use crate::scrub::support;

mod accounts;
mod attacks;
mod hygiene;
mod keys;
mod kit;
mod rewrite;
mod stolen_disk;
mod traversal;
mod watch;
