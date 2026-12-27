//! Every integration test of this crate in one program: one link instead of 12. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod common;
mod decoder_strict;
mod frame_codec;
mod fuzz_parser;
mod job_tables;
mod plan_schema;
mod policy_cpu_plan;
mod policy_rules;
mod protocol_ranges;
mod protocol_strict;
mod roundtrip;
mod session_rules;
mod wire_names;
