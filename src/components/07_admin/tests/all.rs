//! Every integration test of this crate in one program: one link instead of 21. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod account_view;
mod activity;
#[path = "admin_acceptance/main.rs"]
mod admin_acceptance;
#[path = "admin_perf/main.rs"]
mod admin_perf;
mod config;
mod deletion_request;
#[path = "dev_seed/main.rs"]
mod dev_seed;
mod error_codes;
mod health;
mod last_admin;
mod last_admin_races;
#[allow(dead_code)]
#[path = "../../01_identity/tests/support/provider.rs"]
mod provider;
mod purge_support;
#[path = "purger/main.rs"]
mod purger;
mod purger_idle;
#[path = "purger_logs/main.rs"]
mod purger_logs;
mod space_limits;
mod support;
mod user_audit;
mod user_forbidden;
mod user_list;
mod user_quota;
mod user_unknown;
mod user_update;
