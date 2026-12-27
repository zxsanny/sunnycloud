//! AZ-4540 key delivery to data servers: the sealed bundle on a real PostgreSQL 18 and a real 04 keyring (AC-1),
//! its anchoring by the data server's own key check (AC-2), the rotation gate (AC-3, AC-4), the replication password
//! made live on confirmation (AC-5) and installed keys usable at once (AC-6).

mod confirm;
mod gate;
mod receive;
mod receiver_password;
mod seal;
pub(crate) mod support;
