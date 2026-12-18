//! The data server role's section of the key table, typed (AZ-4521). Only `sunnycloud data-server ...` reads it; a
//! main server sets none of these keys. Every folder lives under `data_server_root`, apart from 04's blob root.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sc_config::{KeyProblem, Reason, Secret, Settings};

use crate::copy::CopySettings;
use crate::removal::RemovalSettings;
use crate::role::RoleSettings;
use crate::standby::StandbySettings;

/// The main database's name, which the standby copies and the dated copies dump.
pub const DATABASE: &str = "sunnycloud";
/// How long the standby may go without streaming before its copy is rebuilt from a fresh base copy.
const QUIET_LIMIT: Duration = Duration::from_secs(10 * 60);
/// AC-2 of AZ-4518: more than a minute behind is the `database_behind` alarm.
const LAG_LIMIT: Duration = Duration::from_secs(60);
/// Files one copy step and one repair step handle at most; copies one self-check step checks at most.
const STEP_FILES: u32 = 500;
/// 04's default `orphan_sweep_interval`; 12 sets the configured one.
const STAGE_SWEEP: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone)]
pub struct DataServerConfig {
    pub main_url: Option<String>,
    pub root: PathBuf,
    pub check_in_url: Option<Secret<String>>,
    pub pg_bin: PathBuf,
    pub tunnel_port: u64,
    pub max_connections: u64,
    pub tick: Duration,
    pub key_refresh: Duration,
    pub removal_delay: Duration,
    pub space_limit: Option<u64>,
    pub free_floor: u64,
    pub scan_budget: u64,
    pub check_budget: u64,
}

impl DataServerConfig {
    pub fn from_settings(settings: &Settings) -> Self {
        DataServerConfig {
            main_url: settings.data_server_main_url.clone(),
            root: PathBuf::from(&settings.data_server_root),
            check_in_url: settings.check_in_url.clone(),
            pg_bin: PathBuf::from(&settings.data_server_pg_bin),
            tunnel_port: settings.data_server_tunnel_port,
            max_connections: settings.data_server_max_connections,
            tick: settings.data_server_tick.get(),
            key_refresh: settings.data_server_key_refresh.get(),
            removal_delay: settings.data_server_removal_delay.get(),
            space_limit: settings.data_server_space_limit.map(|size| size.bytes()),
            free_floor: settings.data_server_free_floor.bytes(),
            scan_budget: settings.data_server_scan_budget,
            check_budget: settings.data_server_check_budget.bytes(),
        }
    }

    /// Start validation of `data-server run`: the main server's address is required and the root is absolute.
    pub fn validate(&self) -> Vec<KeyProblem> {
        let mut problems = Vec::new();
        if self
            .main_url
            .as_deref()
            .is_none_or(|url| url.trim().is_empty())
        {
            problems.push(KeyProblem::new(
                "data_server_main_url",
                Reason::MissingRequired,
            ));
        }
        if !self.root.is_absolute() {
            problems.push(KeyProblem::new("data_server_root", Reason::WrongType));
        }
        problems
    }

    /// The main server's address; empty when unset (refused by [`DataServerConfig::validate`]).
    pub fn main_url(&self) -> &str {
        self.main_url.as_deref().unwrap_or_default().trim()
    }

    pub fn credentials_folder(&self) -> PathBuf {
        self.root.join("credentials")
    }

    pub fn key_folder(&self) -> PathBuf {
        self.root.join("keys")
    }

    /// The file the setup leaves the join code in; removed after the join.
    pub fn join_code_file(&self) -> PathBuf {
        self.root.join("join-code")
    }

    pub fn state_root(&self) -> PathBuf {
        self.root.join("state")
    }

    pub fn staging_root(&self) -> PathBuf {
        self.root.join("staging")
    }

    pub fn book_root(&self) -> PathBuf {
        self.root.join("book")
    }

    /// The folders holding one subfolder per enrolment, cleared of other enrolments after a join.
    pub fn enrolment_roots(&self) -> [PathBuf; 3] {
        [self.state_root(), self.staging_root(), self.book_root()]
    }

    /// The standby's socket folder, where the replica and the dated copies connect.
    pub fn run_dir(&self) -> PathBuf {
        self.root.join("standby-run")
    }

    pub fn dated_folder(&self) -> PathBuf {
        self.root.join("dated")
    }

    /// The replica's URL: the API role over the standby's private socket, the folder percent-encoded.
    pub fn replica_url(&self) -> String {
        let folder = self.run_dir();
        let mut encoded = String::new();
        for byte in folder.to_string_lossy().bytes() {
            if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
                encoded.push(char::from(byte));
            } else {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
        format!("postgres://sunnycloud@localhost/{DATABASE}?host={encoded}")
    }

    pub fn standby(&self, state_folder: &Path) -> StandbySettings {
        StandbySettings {
            bin_dir: self.pg_bin.clone(),
            data_dir: self.root.join("standby"),
            run_dir: self.run_dir(),
            state_folder: state_folder.to_path_buf(),
            tunnel_port: self.tunnel_port(),
            max_connections: u32::try_from(self.max_connections).unwrap_or(u32::MAX),
        }
    }

    pub fn copy(&self) -> CopySettings {
        CopySettings {
            space_limit: self.space_limit,
            free_floor: self.free_floor,
            scan_budget: budget(self.scan_budget),
            check_budget: self.check_budget,
            ..CopySettings::default()
        }
    }

    pub fn removal(&self) -> RemovalSettings {
        RemovalSettings {
            delay: self.removal_delay,
            scan_budget: budget(self.scan_budget),
            ..RemovalSettings::default()
        }
    }

    pub fn role(&self) -> RoleSettings {
        RoleSettings {
            tick: self.tick,
            key_refresh: self.key_refresh,
            step_files: STEP_FILES,
            check_files: STEP_FILES,
            clock_limit: RemovalSettings::default().clock_limit,
            space_limit: self.space_limit,
            tunnel_port: self.tunnel_port(),
            stage_sweep: STAGE_SWEEP,
        }
    }

    pub fn quiet_limit(&self) -> Duration {
        QUIET_LIMIT
    }

    pub fn lag_limit(&self) -> Duration {
        LAG_LIMIT
    }

    fn tunnel_port(&self) -> u16 {
        u16::try_from(self.tunnel_port).unwrap_or(u16::MAX)
    }
}

fn budget(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use sqlx::postgres::PgConnectOptions;

    use super::*;

    /// The replica's URL parses and points at the standby's socket folder (a space in the root included).
    #[test]
    fn the_replica_url_names_the_standby_socket_folder() {
        // Arrange
        let config = DataServerConfig {
            main_url: None,
            root: PathBuf::from("/srv/data server"),
            check_in_url: None,
            pg_bin: PathBuf::new(),
            tunnel_port: 1,
            max_connections: 1,
            tick: Duration::from_secs(1),
            key_refresh: Duration::from_secs(1),
            removal_delay: Duration::from_secs(1),
            space_limit: None,
            free_floor: 0,
            scan_budget: 1,
            check_budget: 1,
        };

        // Act
        let options: PgConnectOptions = config.replica_url().parse().expect("a postgres URL");

        // Assert
        assert_eq!(
            options.get_socket(),
            Some(&PathBuf::from("/srv/data server/standby-run"))
        );
        assert_eq!(options.get_database(), Some(DATABASE));
    }
}
