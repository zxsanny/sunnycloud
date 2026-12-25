//! The registry-driven security matrices (E-21/c18, IT-11-6, IT-11-10, IT-11-11): the CSRF matrix (AC-58) and
//! the two-account matrix (AC-59), generated from `HttpServer::openapi()` and run by one runner on the Mode S
//! server.

mod coverage;
mod csrf;
mod document;
mod gates;
mod gates_identity;
mod gates_shared_tree;
mod gates_shared_uploads;
mod gates_storage_machines;
mod gates_trash;
mod gates_user_shares;
mod gates_vault;
mod gates_versions;
mod idor;
mod plans;
mod run;
mod run_idor;
mod samples;
mod samples_admin;
mod samples_data_server;
mod samples_shared;
mod samples_storage_machine;
mod synth;
mod target;
mod vault;
mod world;
