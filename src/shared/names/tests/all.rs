//! Every integration test of this crate in one program: one link instead of 9. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod accept_reject;
mod common;
mod conflict;
mod corpus;
mod escape;
mod key;
mod path_portable;
mod perf;
mod properties;
mod sealed;
