//! Every integration test of this crate in one program: one link instead of 2. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

#[path = "run_backup/main.rs"]
mod run_backup;
mod set_server;
