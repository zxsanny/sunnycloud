//! The lent computer's section of the key table, typed. Only `sunnycloud storage-machine ...` reads it.

use std::path::{Path, PathBuf};

use sc_config::{KeyProblem, Reason, Settings};

use super::LenderSettings;

#[derive(Debug, Clone)]
pub struct LenderConfig {
    pub server_url: Option<String>,
    /// The lent folder. The token lives in it too, so with the disk not mounted the program finds no token and stops
    /// instead of filling the disk underneath.
    pub root: PathBuf,
    pub limit: Option<u64>,
    pub free_floor: u64,
}

impl LenderConfig {
    pub fn from_settings(settings: &Settings) -> Self {
        LenderConfig {
            server_url: settings.storage_machine_server_url.clone(),
            root: PathBuf::from(&settings.storage_machine_root),
            limit: settings.storage_machine_limit.map(|size| size.bytes()),
            free_floor: settings.storage_machine_free_floor.bytes(),
        }
    }

    /// Start validation: the server's address and the limit are required, and the folder is absolute.
    pub fn validate(&self) -> Vec<KeyProblem> {
        let mut problems = Vec::new();
        if self.server_url().is_empty() {
            problems.push(KeyProblem::new(
                "storage_machine_server_url",
                Reason::MissingRequired,
            ));
        }
        if self.limit.is_none() {
            problems.push(KeyProblem::new(
                "storage_machine_limit",
                Reason::MissingRequired,
            ));
        }
        if !self.root.is_absolute() {
            problems.push(KeyProblem::new("storage_machine_root", Reason::WrongType));
        }
        problems
    }

    /// The main server's address; empty when unset (refused by [`LenderConfig::validate`]).
    pub fn server_url(&self) -> &str {
        self.server_url.as_deref().unwrap_or_default().trim()
    }

    /// The file the setup leaves the join code in; removed after the join.
    pub fn join_code_file(&self) -> PathBuf {
        self.root.join("join-code")
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn settings(&self) -> LenderSettings {
        LenderSettings {
            limit: self.limit.unwrap_or(0),
            free_floor: self.free_floor,
            ..LenderSettings::default()
        }
    }
}
