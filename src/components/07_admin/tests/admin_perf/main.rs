//! Admin load suite PT-07-1 and PT-07-2 (AZ-3824) on a real PostgreSQL 18 over the real components. Each scenario has
//! a `functional` test that runs in CI on any host with a small load and asserts only what does not depend on the
//! hardware (0% errors, correct answers, connections, statements per call, the end state); its times are printed,
//! not judged.

#[path = "../purge_support/mod.rs"]
mod purge_support;
#[path = "../support/mod.rs"]
mod support;

mod background;
mod listing;
mod load;
mod pool_repo;
mod purge_load;
