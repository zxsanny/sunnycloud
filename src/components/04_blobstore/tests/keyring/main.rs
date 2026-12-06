//! Master keyring (AZ-3725) and its transfer to a data server (AZ-4538): key files, `.keycheck` on a real volume
//! folder, `blobs` rows on a real PostgreSQL 18 (`DATABASE_URL`, a superuser URL), real XChaCha20-Poly1305 wraps
//! and real HPKE seals.

mod init;
mod rotation;
mod start;
mod support;
mod transfer;
mod transfer_support;
mod wrap;
