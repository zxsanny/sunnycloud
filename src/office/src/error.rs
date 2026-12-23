use std::io;

use sc_config::ConfigError;

#[derive(Debug, thiserror::Error)]
pub enum OfficeError {
    #[error("usage: office-runner [health]")]
    Usage,
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("{what}: {source}")]
    Io {
        what: &'static str,
        source: io::Error,
    },
    #[error("the socket path is taken by something that is no socket")]
    NotASocket,
    #[error("the kernel cannot shut an engine off from files and network (Landlock)")]
    NoLandlock,
    #[error("no engine can run here: {0}")]
    NoEngine(String),
    #[error("landlock: {0}")]
    Landlock(#[from] landlock::RulesetError),
    #[error("landlock: {0}")]
    LandlockPath(#[from] landlock::PathFdError),
}

impl OfficeError {
    pub(crate) fn io(what: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| OfficeError::Io { what, source }
    }
}
