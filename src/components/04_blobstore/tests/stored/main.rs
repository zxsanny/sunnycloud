//! `StoredBlobs` (AZ-4512): files handed out, checked and installed in their stored (encrypted) form, on real files the
//! real writer wrote, rows on a real PostgreSQL 18. Damage is done to the files themselves. Also the volume's usage,
//! the held ids and the removal of a held copy (AZ-4514).

mod checks;
mod handout;
mod held;
mod install;
mod keys;
mod kit;
mod lent;
mod motion;
mod moved;
mod moved_system_scope_repo;
#[allow(dead_code)]
#[path = "../reader/support.rs"]
mod support;
mod usage;
