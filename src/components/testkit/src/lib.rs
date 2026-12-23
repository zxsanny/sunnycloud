//! Test support for the component suites that needs the `contracts` ports (dev-dependency only).

mod account_repo;
mod guard;
mod vault;

pub use guard::StateGuard;
pub use vault::{envelope, sealed_name, sealed_name_v1};
