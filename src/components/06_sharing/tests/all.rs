//! Every integration test of this crate in one program: one link instead of 3. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

#[path = "share_abuse/main.rs"]
mod share_abuse;
#[path = "share_security/main.rs"]
mod share_security;
#[path = "sharing/main.rs"]
mod sharing;
