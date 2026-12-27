//! Every integration test of this crate in one program: one link instead of 10. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

#[path = "copy/main.rs"]
mod copy;
#[path = "enrolment/main.rs"]
mod enrolment;
#[path = "enrolment_logs/main.rs"]
mod enrolment_logs;
#[path = "key_delivery/main.rs"]
mod key_delivery;
#[path = "key_delivery_logs/main.rs"]
mod key_delivery_logs;
#[path = "lending/main.rs"]
mod lending;
#[path = "lent/main.rs"]
mod lent;
#[path = "removal/main.rs"]
mod removal;
#[path = "repair/main.rs"]
mod repair;
#[path = "replication/main.rs"]
mod replication;
