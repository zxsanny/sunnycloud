//! Every integration test of this crate in one program: one link instead of 7. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod common;
mod dto;
mod hashing;
mod keys;
mod page_check;
mod planner_property;
mod planner_reactions;
mod server_url;
