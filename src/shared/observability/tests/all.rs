//! Every integration test of this crate in one program: one link instead of 5. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod common;
mod logging_global;
mod logging_redaction;
mod logging_schema;
mod metrics;
mod ops_router;
