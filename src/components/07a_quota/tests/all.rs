//! Every integration test of this crate in one program: one link instead of 20. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod admin_errors;
mod concurrency;
mod config;
mod errors;
mod ledger;
mod ledger_locks;
mod ledger_race;
mod ledger_warn;
mod lifecycle;
mod limit_log;
mod limits;
mod migration;
mod recompute;
mod recompute_log;
mod rls;
mod security_inputs;
mod security_scoping;
mod shared_space;
mod support;
mod views;
mod views_statement_repo;
#[path = "support/workload.rs"]
mod workload;
