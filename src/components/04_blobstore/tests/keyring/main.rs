//! Master keyring (AZ-3725) and its transfer to a data server (AZ-4538, AZ-4540): key files, `.keycheck` on a real
//! volume folder, `blobs` rows on a real PostgreSQL 18 (`DATABASE_URL`, a superuser URL), real XChaCha20-Poly1305
//! wraps and real HPKE seals.

mod init;
mod rotation;
mod seal;
mod start;
pub(crate) mod support;
mod transfer;
mod transfer_context;
mod transfer_reload;
pub(crate) mod transfer_support;
mod wrap;
