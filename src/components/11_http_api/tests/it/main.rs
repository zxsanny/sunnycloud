//! Integration tests of the HTTP API crate over real TCP (Mode S harness). Later E-21 tasks add modules here.

mod abuse;
mod auth;
mod cap;
mod content;
mod csrf;
mod datapath;
mod doctor;
mod errors;
mod h2_settings;
mod harness;
mod harness_scripting;
mod identity;
mod keepalive;
mod lifecycle;
mod limits;
mod matrices;
mod middleware;
mod ops;
mod ops_metrics;
mod realtime;
mod registry;
mod sharing;
mod shutdown;
mod vault;
mod version;
mod worker;
