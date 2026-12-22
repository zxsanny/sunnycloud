//! AZ-4739 on a real PostgreSQL 18: who may lend, the one-time join, a person's own computers only, removal, and what
//! the token of a lent computer opens.

#[allow(dead_code)]
#[path = "../key_delivery/support.rs"]
mod kd;

mod account_repo;
mod join;
mod people;
mod support;
mod token;
