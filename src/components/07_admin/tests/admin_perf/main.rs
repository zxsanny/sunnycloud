//! Admin statement-count test PT-07-1 (AZ-3824) on a real PostgreSQL 18 over the real components: a page of
//! `list_users` runs two data statements. The load scenarios were removed with the perf tier (owner decision
//! 2026-12-03).

#[path = "../support/mod.rs"]
mod support;

mod listing;
