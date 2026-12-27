//! Every integration test of this crate in one program: one link instead of 2. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

#[path = "transfer/main.rs"]
mod transfer;
#[path = "volume_floor/main.rs"]
mod volume_floor;
