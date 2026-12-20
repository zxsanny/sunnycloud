//! The identity, account and admin handlers of 11 (E-21/c12): sign-in, sessions, devices, the own account and the
//! admin routes over the whole server on real TCP, with the ports of 01 and 07 as recording stubs and 01's
//! authenticator as a double.

mod account;
mod admin;
mod device_login_e2e;
mod devices;
mod google_drive;
mod google_drive_folders;
mod google_drive_runs;
mod limits;
mod link;
mod operations;
mod redaction;
mod registry;
mod renewal;
mod session_tokens_e2e;
mod sessions;
mod signin;
mod support;
mod tls_terminator;
