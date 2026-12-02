//! The shared start-check helpers of the identity config tests: a valid section and a refusal that names its key.

#![allow(dead_code)]

use sc_config::KeyProblem;
use sunnycloud_identity::IdentityConfig;

use crate::support::{identity_config, load_settings};

pub fn valid() -> IdentityConfig {
    identity_config(&load_settings(&[]))
}

pub fn keys(problems: &[KeyProblem]) -> Vec<&str> {
    problems
        .iter()
        .map(|problem| problem.key.as_str())
        .collect()
}

/// Refused with the key named, and accepted once `fix` is applied.
pub fn assert_refused_then_accepted(
    key: &str,
    break_it: impl FnOnce(&mut IdentityConfig),
    fix: impl FnOnce(&mut IdentityConfig),
) {
    refused_then_accepted(valid(), key, break_it, fix);
}

pub fn refused_then_accepted(
    mut config: IdentityConfig,
    key: &str,
    break_it: impl FnOnce(&mut IdentityConfig),
    fix: impl FnOnce(&mut IdentityConfig),
) {
    break_it(&mut config);
    let refused = config.validate();
    assert_eq!(keys(&refused), [key]);
    assert!(
        refused[0].to_string().starts_with(key),
        "message does not name the key: {}",
        refused[0]
    );
    fix(&mut config);
    assert_eq!(config.validate(), Vec::new());
}
