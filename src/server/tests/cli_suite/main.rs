//! AZ-3813: the cross-command cases of IT-12 at the CLI boundary. The per-command cases live in the command tasks'
//! test files; this binary owns what no single command task proves: one exit and JSON rule for every command and
//! the secret channel across commands. `it12_coverage_map.md` (kept in `tests/`) assigns every IT-12 result to a place.

mod common;
#[path = "../config_support/mod.rs"]
mod config_support;
mod exit_rules;
mod lazy;
mod secret_channel;
#[path = "../support/mod.rs"]
mod support;
