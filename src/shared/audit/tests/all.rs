//! Every integration test of this crate in one program: one link instead of 4. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod export;
mod privileges;
mod retention;
mod support;
mod writer;
