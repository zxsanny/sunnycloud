//! 06 sharing: share links for visitors without an account, and shares between users. Depends on `contracts` and the
//! helpers only.
//!
//! This crate holds the typed configuration section with the grant key rule, the owner side of the links
//! (`PgShareService`: create, list, revoke) and, as its `PublicShareService`, the visitor's `open`,
//! `verify_password` (a bounded Argon2id check that issues a stateless HMAC access grant, `grant`),
//! `authorize_content` and `authorize_derived` (one system-scope lookup by token hash in `lookup_repo`, then the
//! same target reads in every case, nothing cached), the AC-20 counters of those four on the shared `AbuseLimiter`
//! (`abuse`: invalid tokens per address, wrong passwords per link), and the account erase hook
//! (`PgShareLifecycle`).
//! The schema is `src/migrations/*_create_share_tables.*.sql`: `share_links`, whose composite foreign key to the
//! tree's `nodes` cascades, so a purged file removes its links. Only the SHA-256 of a token and the Argon2id PHC
//! string of a password are stored.
//!
//! Shares between users (ADR-020) are `node_shares` (`src/migrations/*_create_share_members_table.*.sql`),
//! `PgUserShareService` and the `PgShareGuard` that 02 calls inside a member's write.

mod abuse;
mod config;
mod content;
mod error;
mod grant;
mod lifecycle;
mod lookup_repo;
mod member_repo;
mod members;
mod password;
mod public;
mod secret;
mod service;
mod share_repo;
mod smtp;
mod target;
mod upload_link;
mod vault_mail;

pub use config::{
    ARGON2_PARAMS_KEY, GRANT_KEY_KEY, GRANT_KEY_MIN_BYTES, PASSWORD_MAX_CONCURRENCY_KEY,
    ShareConfig,
};
pub use error::SharingError;
pub use lifecycle::PgShareLifecycle;
pub use members::{PgShareGuard, PgUserShareService};
pub use secret::SHARE_TOKEN_PREFIX;
pub use service::PgShareService;
pub use smtp::{MailConfig, SmtpMailer};
pub use upload_link::PgUploadLinkGuard;
pub use vault_mail::ShareMail;
