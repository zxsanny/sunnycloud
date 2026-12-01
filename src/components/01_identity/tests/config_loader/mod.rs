//! The start check of 01's rules through the loader `serve` uses: the loader's own problems first, then
//! `IdentityConfig::validate` of the loaded settings, one refusal, a key reported once.

#![allow(dead_code)]

use sc_config::{
    ApiSettings, ConfigError, ConfigSources, Environment, KeyProblem, Reason, TABLE, load,
};
use sunnycloud_identity::IdentityConfig;

/// Secret files of every required secret plus `secrets`, public URL `url` (none when `None`), the variables
/// `env` and no provider key unless named.
pub fn sources(
    environment: Environment,
    url: Option<&str>,
    env: &[(&str, &str)],
    secrets: &[&str],
) -> (tempfile::TempDir, ConfigSources) {
    let dir = tempfile::tempdir().expect("scratch dir");
    let required = TABLE
        .iter()
        .filter(|spec| spec.secret && spec.default.is_none() && !spec.optional)
        .map(|spec| spec.key);
    for key in required.chain(secrets.iter().copied()) {
        std::fs::write(dir.path().join(key), "sample-secret\n").expect("write secret file");
    }
    let mut sources = ConfigSources {
        secrets_dir: dir.path().to_path_buf(),
        environment,
        ..ConfigSources::default()
    };
    let public_url = url.map(|url| ("SUNNYCLOUD_PUBLIC_URL", url));
    for (key, value) in public_url.iter().chain(env) {
        sources.env.insert((*key).to_owned(), (*value).to_owned());
    }
    (dir, sources)
}

/// Every problem of one start, `None` when it starts.
pub fn refusal(sources: &ConfigSources) -> Option<Vec<KeyProblem>> {
    match load::<ApiSettings>(sources) {
        Err(ConfigError::Invalid(problems)) => Some(problems),
        Err(other) => panic!("not a list of problems: {other:?}"),
        Ok(settings) => {
            let problems = IdentityConfig::from_settings(&settings).validate();
            (!problems.is_empty()).then_some(problems)
        }
    }
}

pub fn missing(keys: &[&str]) -> Vec<KeyProblem> {
    keys.iter()
        .map(|key| KeyProblem::new(*key, Reason::MissingRequired))
        .collect()
}
