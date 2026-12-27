//! Every integration test of this crate in one program: one link instead of 28. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod api_clock;
mod api_credentials;
mod api_input;
mod api_output;
mod api_status;
mod api_support;
mod binary;
mod clock_poll;
mod config;
mod decoder_calls;
mod decoder_gate;
mod decoder_hostile;
mod decoder_idle;
mod decoder_memory;
mod decoder_support;
mod ops;
mod process_support;
mod scratch;
mod slot_loop_config;
mod slot_loop_flow;
mod slot_loop_lanes;
mod slot_loop_lease;
mod slot_loop_logs;
mod slot_loop_nvenc;
mod slot_loop_reactions;
mod slot_loop_reconnect;
mod slot_loop_retry;
mod slot_loop_shutdown;
mod slot_loop_watchdog;
mod slot_support;
mod supervisor;
mod supervisor_support;
mod support;
mod worker_metrics;
