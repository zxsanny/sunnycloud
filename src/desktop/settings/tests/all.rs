//! Every integration test of this crate in one program: one link instead of 6. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod calls;
mod common;
mod hostile;
mod reconnect;
mod timeout;
mod trust_unix;
mod trust_windows;
