//! Every integration test of this crate in one program: one link instead of 8. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod epoch_bump_log;
#[path = "feed/main.rs"]
mod feed;
mod feed_log_audit;
mod hold_exhaustion;
mod hold_missed_wake_log;
mod missing_row_log;
mod notifier_lifecycle;
#[path = "via_tree/main.rs"]
mod via_tree;
