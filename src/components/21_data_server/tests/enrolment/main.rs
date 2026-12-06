//! AZ-4511 enrolment of data servers on a real PostgreSQL 18: add and join with a one-time code (AC-1, AC-2), the
//! data server's own token only (AC-3), rotation (AC-4), revoke (AC-5), enrolments from before a restore (AC-6),
//! never by a user (AC-7), and the data server's credentials folder.

#[allow(dead_code)]
#[path = "../key_delivery/support.rs"]
mod kd;

mod admin;
mod auth;
mod credentials;
mod join;
mod support;
